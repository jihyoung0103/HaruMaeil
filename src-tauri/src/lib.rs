mod google;
mod holiday;
mod update;

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Runtime, WebviewWindow};
use tauri_plugin_sql::{Migration, MigrationKind};
use tauri_plugin_wallpaper::{AttachRequest, DetachRequest, WallpaperExt};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

/// event와 task를 한 테이블에. 달 조회할 때 두 번 긁어서 합치지 않으려고.
/// at = event의 시작 / task의 마감 (epoch ms). end_at은 event에만.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS items (
  id     TEXT PRIMARY KEY,
  title  TEXT NOT NULL,
  kind   TEXT NOT NULL,
  at     INTEGER NOT NULL,
  end_at INTEGER,
  done   INTEGER NOT NULL DEFAULT 0,
  source TEXT NOT NULL DEFAULT 'local'
);
CREATE INDEX IF NOT EXISTS items_at ON items(at);
";

/// v2: 항목마다 어느 캘린더(구글 캘린더 하나, 할 일 목록 하나, 공휴일, 내 일정)에 속하는지.
/// 색·이름은 캘린더에 둔다. 날짜 없는 항목(마감 없는 할 일)을 담을 수 있게 at을 NULL 허용.
/// source 컬럼은 calendar_id가 대신하므로 테이블을 다시 만든다 — SQLite는 컬럼 삭제·제약 변경이 안 된다.
/// 구글 항목은 원격의 캐시라 버리고 다음 가져오기 때 다시 받는다. 직접 만든 것만 옮긴다.
/// 이 SQL도 적용된 뒤에는 체크섬 때문에 고치지 말고 v3를 추가할 것.
const SCHEMA_V2: &str = "
CREATE TABLE calendars (
  id    TEXT PRIMARY KEY,
  name  TEXT NOT NULL,
  color TEXT NOT NULL
);
INSERT INTO calendars (id, name, color) VALUES ('local', '내 일정', '#4a86e8');

CREATE TABLE items_v2 (
  id          TEXT PRIMARY KEY,
  calendar_id TEXT NOT NULL REFERENCES calendars(id) ON DELETE CASCADE,
  title       TEXT NOT NULL,
  kind        TEXT NOT NULL,
  at          INTEGER,
  end_at      INTEGER,
  done        INTEGER NOT NULL DEFAULT 0
);

INSERT INTO items_v2 (id, calendar_id, title, kind, at, end_at, done)
  SELECT id, 'local', title, kind, at, end_at, done FROM items WHERE source = 'local';

DROP TABLE items;
ALTER TABLE items_v2 RENAME TO items;
CREATE INDEX items_at ON items(at);
CREATE INDEX items_calendar ON items(calendar_id);
";

/// v3: 구글에서 일정마다 따로 고른 색. NULL이면 캘린더 색을 쓴다.
const SCHEMA_V3: &str = "ALTER TABLE items ADD COLUMN color TEXT;";

/// v4: 종일 여부. 구글은 종일 일정에 start.dateTime 없이 start.date만 준다.
/// 자정 시작으로 어림하면 00:00에 시작하는 일정을 종일로 잘못 본다.
/// 할 일(구글 할 일은 날짜만 유효)과 공휴일은 전부 종일. 구글 일정은 다음 가져오기 때 정확해진다.
const SCHEMA_V4: &str = "
ALTER TABLE items ADD COLUMN all_day INTEGER NOT NULL DEFAULT 0;
UPDATE items SET all_day = 1 WHERE kind = 'task' OR calendar_id = 'holiday:kr';
";

/// v5: 캘린더별 켜고 끄기. 처음 받을 때 구글 설정을 따라 정하고, 그 뒤로는 사용자가 고른 값이 남는다
const SCHEMA_V5: &str = "ALTER TABLE calendars ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;";
const SCHEMA_V6: &str = "ALTER TABLE calendars ADD COLUMN readonly INTEGER NOT NULL DEFAULT 0;";
/// 앱 설정(주 시작 요일 등). localStorage는 개발 빌드(localhost)와 설치 빌드(tauri://)가 따로 써서 옮김
const SCHEMA_V7: &str = "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);";

/// 위젯 위치·크기. 위치는 화면 좌표(모니터 배치 기준)로 저장한다.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct WidgetRect {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    /// 설정에서 위젯을 끈 상태. 예전 파일엔 없으니 기본값(켜짐)
    #[serde(default)]
    hidden: bool,
}

const DEFAULT_RECT: WidgetRect = WidgetRect {
    x: 40,
    y: 40,
    w: 360,
    h: 320,
    hidden: false,
};

/// 모니터 (x, y, w, h). 위젯 중심에서 가장 가까운 모니터(중심이 들어 있으면 거리 0) 안으로
/// 끌어온다. 모니터를 빼거나 배치를 바꿔 허공에 있던 위젯도 이걸로 돌아온다.
fn fit_on_screen(r: WidgetRect, monitors: &[(i32, i32, u32, u32)]) -> WidgetRect {
    let (cx, cy) = (r.x as i64 + r.w as i64 / 2, r.y as i64 + r.h as i64 / 2);
    let dist = |&&(x, y, w, h): &&(i32, i32, u32, u32)| {
        let dx = (x as i64 - cx).max(cx - (x as i64 + w as i64 - 1)).max(0);
        let dy = (y as i64 - cy).max(cy - (y as i64 + h as i64 - 1)).max(0);
        dx * dx + dy * dy
    };
    let Some(&(mx, my, mw, mh)) = monitors.iter().min_by_key(dist) else {
        return r;
    };
    let (w, h) = (r.w.min(mw), r.h.min(mh));
    WidgetRect {
        x: r.x.clamp(mx, mx + (mw - w) as i32),
        y: r.y.clamp(my, my + (mh - h) as i32),
        w,
        h,
        ..r
    }
}

fn monitors<R: Runtime>(win: &WebviewWindow<R>) -> Vec<(i32, i32, u32, u32)> {
    win.available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height))
        .collect()
}

fn pos_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("widget.json"))
}

fn load_rect(app: &AppHandle) -> WidgetRect {
    pos_path(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(DEFAULT_RECT)
}

/// 저장된 자리를 지금 연결된 모니터 안으로 맞춰서
fn saved_rect(app: &AppHandle, win: &WebviewWindow) -> WidgetRect {
    fit_on_screen(load_rect(app), &monitors(win))
}

fn save_rect(app: &AppHandle, pos: WidgetRect) {
    let Some(path) = pos_path(app) else { return };
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string(&pos) {
        let _ = fs::write(path, json);
    }
}

/// 가상 화면 원점. WorkerW 자식 좌표는 여기가 (0,0)이라 붙은 상태에선 이만큼 빼야 한다.
/// tauri의 primary_monitor()는 주 모니터를 안 돌려줄 때가 있어 직접 최솟값을 구한다.
fn virtual_origin<R: Runtime>(win: &WebviewWindow<R>) -> (i32, i32) {
    win.available_monitors()
        .map(|ms| {
            (
                ms.iter().map(|m| m.position().x).min().unwrap_or(0),
                ms.iter().map(|m| m.position().y).min().unwrap_or(0),
            )
        })
        .unwrap_or((0, 0))
}

/// 벽지 레이어에 붙은 상태에서 화면 좌표 rect 자리에 놓기
fn place_attached<R: Runtime>(win: &WebviewWindow<R>, rect: WidgetRect) {
    let (vx, vy) = virtual_origin(win);
    let _ = win.set_size(PhysicalSize::new(rect.w, rect.h));
    let _ = win.set_position(PhysicalPosition::new(rect.x - vx, rect.y - vy));
}

/// 위치 조정 모드 토글.
/// on  → 벽지 레이어에서 떼내 일반 창으로. 그래야 입력을 받아 드래그가 된다.
/// off → 현재 위치를 저장하고 다시 아이콘 뒤로.
#[tauri::command]
fn widget_edit(app: AppHandle, on: bool) -> Result<(), String> {
    let win = app
        .get_webview_window("widget")
        .ok_or("위젯 창을 찾을 수 없음")?;

    if on {
        app.wallpaper()
            .detach(DetachRequest::new("widget"))
            .map_err(|e| e.to_string())?;
        // 떼어낸 뒤에는 화면 좌표 그대로
        let rect = saved_rect(&app, &win);
        let _ = win.set_size(PhysicalSize::new(rect.w, rect.h));
        let _ = win.set_position(PhysicalPosition::new(rect.x, rect.y));
        let _ = win.set_always_on_top(true);
        let _ = win.set_focus();
    } else {
        if let (Ok(p), Ok(s)) = (win.outer_position(), win.outer_size()) {
            save_rect(
                &app,
                WidgetRect {
                    x: p.x,
                    y: p.y,
                    w: s.width,
                    h: s.height,
                    hidden: false,
                },
            );
        }
        let _ = win.set_always_on_top(false);
        app.wallpaper()
            .attach(AttachRequest::new("widget"))
            .map_err(|e| e.to_string())?;
        place_attached(&win, saved_rect(&app, &win));
    }
    Ok(())
}

// ---------- 윈도우 시작 시 자동 실행 ----------
// 레지스트리 Run 키에 이 인자를 붙여 등록한다. 이 인자로 켜지면 메인 창은 숨긴 채(트레이·위젯만) 시작
const AUTOSTART_ARG: &str = "--autostart";

#[tauri::command]
fn autostart_get(app: AppHandle) -> Result<bool, String> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn autostart_set(app: AppHandle, on: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let a = app.autolaunch();
    // 등록이 없는데 끄면 "파일을 찾을 수 없음"이 난다 — 이미 꺼진 것이니 성공으로
    if !on && !a.is_enabled().unwrap_or(true) {
        return Ok(());
    }
    if on { a.enable() } else { a.disable() }.map_err(|e| e.to_string())
}

/// 자동 실행으로 켜졌나 — 그럼 메인 창을 띄우지 않는다
#[tauri::command]
fn started_hidden() -> bool {
    std::env::args().any(|a| a == AUTOSTART_ARG)
}

#[tauri::command]
fn widget_visible(app: AppHandle) -> bool {
    !load_rect(&app).hidden
}

/// 설정의 위젯 켜기/끄기. 다음 실행에도 유지되게 widget.json에 같이 저장한다
#[tauri::command]
fn widget_show(app: AppHandle, on: bool) -> Result<(), String> {
    let win = app
        .get_webview_window("widget")
        .ok_or("위젯 창을 찾을 수 없음")?;
    save_rect(&app, WidgetRect { hidden: !on, ..load_rect(&app) });
    if on {
        win.show().map_err(|e| e.to_string())?;
        app.wallpaper()
            .attach(AttachRequest::new("widget"))
            .map_err(|e| e.to_string())?;
        place_attached(&win, saved_rect(&app, &win));
    } else {
        win.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 숨긴(또는 최소화한) 메인 창을 앞으로. 트레이와 두 번째 실행이 같이 쓴다
fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// 작업 표시줄 알림 영역 아이콘. 메인 창을 닫아도 앱이 살아 있으니 여기서 다시 열고 끈다.
/// 왼쪽 클릭은 바로 열기, 오른쪽 클릭은 메뉴
fn tray<R: Runtime>(app: &tauri::App<R>) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let open = MenuItem::with_id(app, "open", "하루매일 열기", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("하루매일")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show_main(app),
            // 창 크기는 window-state 플러그인이 앱이 끝날 때 저장한다
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();

    // 두 번 켜지 못하게. 두 번째 실행은 이미 떠 있는 창을 앞으로 보내고 스스로 끝난다.
    // 개발 빌드에는 걸지 않는다 — 잠금이 앱 식별자 기준이라, 시작프로그램으로 떠 있는
    // 릴리스 앱 때문에 `npm run tauri dev`가 바로 죽는다.
    // 이 플러그인은 가장 먼저 등록해야 한다.
    #[cfg(not(debug_assertions))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app)
        }));
    }

    builder
        // 메인 창 크기·위치·최대화 상태를 기억한다.
        // 위젯은 제외 — 위젯은 바탕화면 레이어 좌표로 widget.json에 따로 저장하고,
        // 붙은 상태에서는 좌표 기준이 달라서 이 플러그인이 복원하면 엉뚱한 데로 간다.
        // 보이기는 빼고 맡긴다. 메인 창은 숨긴 채 시작해서 페이지가 첫 화면을 그린 뒤 스스로
        // 보인다(+page.svelte). 처음 크기로 먼저 보였다가 커지면 투명 창에 그 흔적이 흰 선으로 남는다.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&["widget"])
                .with_state_flags(StateFlags::all().difference(StateFlags::VISIBLE))
                .build(),
        )
        // 메인 창을 닫으면 끄지 않고 숨긴다 — 자동 동기화가 메인 창에서 돌고, 위젯은 계속 떠 있어야 해서.
        // 다시 열기·종료는 트레이 아이콘에서. 창 크기는 위 플러그인이 앱이 끝날 때만 쓰므로 닫는 순간 저장한다.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                if let Err(e) = window
                    .app_handle()
                    .save_window_state(StateFlags::all().difference(StateFlags::VISIBLE))
                {
                    eprintln!("[window-state] 창 크기 저장 실패: {e}");
                }
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AUTOSTART_ARG]),
        ))
        .plugin(
            tauri_plugin_sql::Builder::default()
                .add_migrations(
                    "sqlite:harumaeil.db",
                    vec![
                        Migration {
                            version: 1,
                            description: "items",
                            sql: SCHEMA,
                            kind: MigrationKind::Up,
                        },
                        Migration {
                            version: 2,
                            description: "calendars",
                            sql: SCHEMA_V2,
                            kind: MigrationKind::Up,
                        },
                        Migration {
                            version: 3,
                            description: "item color",
                            sql: SCHEMA_V3,
                            kind: MigrationKind::Up,
                        },
                        Migration {
                            version: 4,
                            description: "all day",
                            sql: SCHEMA_V4,
                            kind: MigrationKind::Up,
                        },
                        Migration {
                            version: 5,
                            description: "calendar hidden",
                            sql: SCHEMA_V5,
                            kind: MigrationKind::Up,
                        },
                        Migration {
                            version: 6,
                            description: "calendar readonly",
                            sql: SCHEMA_V6,
                            kind: MigrationKind::Up,
                        },
                        Migration {
                            version: 7,
                            description: "settings",
                            sql: SCHEMA_V7,
                            kind: MigrationKind::Up,
                        },
                    ],
                )
                .build(),
        )
        .plugin(tauri_plugin_wallpaper::init())
        .invoke_handler(tauri::generate_handler![
            update::latest_release,
            autostart_get,
            autostart_set,
            started_hidden,
            widget_edit,
            widget_visible,
            widget_show,
            google::google_status,
            google::google_connect,
            google::google_disconnect,
            google::google_events,
            google::google_tasks,
            google::google_overdue_tasks,
            google::google_add_event,
            google::google_add_task,
            google::google_set_done,
            google::google_delete,
            google::google_get,
            google::google_patch,
            holiday::holidays
        ])
        .setup(|app| {
            tray(app)?;
            if let Some(widget) = app.get_webview_window("widget") {
                if load_rect(app.handle()).hidden {
                    let _ = widget.hide();
                } else {
                    // 바탕화면 아이콘 뒤(WorkerW)로. 실패하면 그냥 일반 창으로 뜸
                    match app.wallpaper().attach(AttachRequest::new("widget")) {
                        Ok(()) => place_attached(&widget, saved_rect(app.handle(), &widget)),
                        Err(e) => eprintln!("[widget] attach 실패: {e}"),
                    }
                }
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::{fit_on_screen, WidgetRect};

    const R: WidgetRect = WidgetRect { x: 100, y: 100, w: 360, h: 320, hidden: false };
    // 주 모니터 1920x1080, 왼쪽에 보조 1280x1024
    const MS: [(i32, i32, u32, u32); 2] = [(0, 0, 1920, 1080), (-1280, 0, 1280, 1024)];

    #[test]
    fn stays_put_when_on_screen() {
        assert_eq!(fit_on_screen(R, &MS), R);
        let left = WidgetRect { x: -1000, ..R };
        assert_eq!(fit_on_screen(left, &MS), left);
    }

    #[test]
    fn pulled_back_when_hanging_off_edge() {
        let r = fit_on_screen(WidgetRect { x: 1800, y: 900, ..R }, &MS);
        assert_eq!((r.x, r.y), (1920 - 360, 1080 - 320));
    }

    #[test]
    fn pulled_onto_remaining_monitor_when_its_monitor_is_gone() {
        // 보조 모니터를 빼서 위젯이 허공에 있음
        let r = fit_on_screen(WidgetRect { x: -1000, ..R }, &MS[..1]);
        assert_eq!((r.x, r.y), (0, 100));
        // 아주 멀리(모니터 배치가 바뀜) 있어도
        let r = fit_on_screen(WidgetRect { x: 9000, y: -5000, ..R }, &MS);
        assert_eq!((r.x, r.y), (1920 - 360, 0));
    }

    #[test]
    fn shrinks_to_fit_small_monitor_and_keeps_hidden_flag() {
        let big = WidgetRect { x: 0, y: 0, w: 3000, h: 2000, hidden: true };
        assert_eq!(fit_on_screen(big, &MS[..1]), WidgetRect { x: 0, y: 0, w: 1920, h: 1080, hidden: true });
    }
}
