//! 구글 캘린더·할 일 연동.
//!
//! 자격증명은 앱에 박는다 — 설치할 때마다 사용자가 넣을 값이 아니다.
//! 데스크톱 앱 유형 클라이언트는 토큰 교환에 client_secret을 요구한다. 구글 문서상 이
//! 값은 "비밀로 취급되지 않는" 값이고 실제 보호는 PKCE가 한다. 다만 공개 저장소에
//! 커밋되면 시크릿 스캐닝에 걸리므로 build.rs가 저장소 밖 파일에서 주입한다.
//! 리프레시 토큰은 OS 자격 증명 저장소(Windows는 자격 증명 관리자)에 둔다.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

use oauth2::{
    basic::{BasicClient, BasicErrorResponseType}, RequestTokenError, reqwest, AuthUrl, AuthorizationCode, ClientId, ClientSecret, CsrfToken,
    PkceCodeChallenge, RedirectUrl, RefreshToken, Scope, TokenResponse, TokenUrl,
};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const EVENTS_URL: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";

/// 동의는 한 번만 받고 캘린더·할일 둘 다 받아둔다. 나중에 쓰기를 붙일 때 재동의가
/// 없도록 읽기 전용(.readonly)이 아닌 전체 스코프를 요청한다.
const SCOPES: [&str; 2] = [
    "https://www.googleapis.com/auth/calendar",
    "https://www.googleapis.com/auth/tasks",
];

const KEYRING_SERVICE: &str = "harumaeil";
const KEYRING_USER: &str = "google-refresh-token";

// ---------- client_id ----------

/// build.rs가 src-tauri/google-client.json에서 읽어 넣는다 (저장소에는 없는 파일)
const CLIENT_ID: &str = env!("GOOGLE_CLIENT_ID");
const CLIENT_SECRET: &str = env!("GOOGLE_CLIENT_SECRET");

fn client_id() -> Option<String> {
    (!CLIENT_ID.is_empty()).then(|| CLIENT_ID.to_string())
}

/// 데스크톱 클라이언트는 토큰 교환에 시크릿을 요구한다. 없으면 구글이
/// "client_secret is missing"으로 거절한다.
fn client_secret() -> Option<ClientSecret> {
    (!CLIENT_SECRET.is_empty()).then(|| ClientSecret::new(CLIENT_SECRET.to_string()))
}

#[derive(Serialize)]
pub struct GoogleStatus {
    #[serde(rename = "hasClientId")]
    pub has_client_id: bool,
    pub connected: bool,
}

#[tauri::command]
pub fn google_status() -> GoogleStatus {
    GoogleStatus {
        has_client_id: client_id().is_some(),
        connected: load_refresh().is_some(),
    }
}

// ---------- 리프레시 토큰 ----------

fn keyring_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())
}

fn load_refresh() -> Option<String> {
    keyring_entry().ok()?.get_password().ok()
}

#[tauri::command]
pub fn google_disconnect() -> Result<(), String> {
    match keyring_entry()?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

// ---------- OAuth ----------

/// 리다이렉트를 딱 한 번 받는다. 127.0.0.1만 듣고, 2분 안에 안 오면 포기한다.
fn wait_for_code(listener: TcpListener, expect_state: &str) -> Result<String, String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() > deadline {
                    return Err("브라우저 로그인이 2분 안에 끝나지 않았습니다".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    stream.set_nonblocking(false).map_err(|e| e.to_string())?;

    let mut request_line = String::new();
    BufReader::new(&stream)
        .read_line(&mut request_line)
        .map_err(|e| e.to_string())?;

    // "GET /?code=...&state=... HTTP/1.1"
    let query = request_line
        .split_whitespace()
        .nth(1)
        .and_then(|p| p.split_once('?'))
        .map(|(_, q)| q.to_string())
        .unwrap_or_default();

    let mut code = None;
    let mut state = None;
    let mut error = None;
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let v = percent_encoding::percent_decode_str(v)
            .decode_utf8_lossy()
            .to_string();
        match k {
            "code" => code = Some(v),
            "state" => state = Some(v),
            "error" => error = Some(v),
            _ => {}
        }
    }

    let body = "<!doctype html><meta charset=\"utf-8\"><body style=\"font-family:sans-serif;padding:3rem\"><p>하루매일에 연결했습니다. 이 창은 닫으셔도 됩니다.</p>";
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );

    if let Some(e) = error {
        return Err(format!("구글이 거절했습니다: {e}"));
    }
    // CSRF 검사 — 이게 없으면 남이 보낸 code를 받아버린다
    if state.as_deref() != Some(expect_state) {
        return Err("state가 일치하지 않습니다 (요청이 변조됐을 수 있음)".into());
    }
    code.ok_or_else(|| "code가 오지 않았습니다".to_string())
}

fn http() -> Result<reqwest::Client, String> {
    reqwest::ClientBuilder::new()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn google_connect(app: AppHandle) -> Result<(), String> {
    let client_id = client_id().ok_or("빌드에 구글 자격증명이 없습니다 (src-tauri/google-client.json)")?;

    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let client = BasicClient::new(ClientId::new(client_id))
        .set_client_secret(client_secret().ok_or("빌드에 구글 클라이언트 시크릿이 없습니다")?)
        .set_auth_uri(AuthUrl::new(AUTH_URL.to_string()).map_err(|e| e.to_string())?)
        .set_token_uri(TokenUrl::new(TOKEN_URL.to_string()).map_err(|e| e.to_string())?)
        .set_redirect_uri(
            RedirectUrl::new(format!("http://127.0.0.1:{port}")).map_err(|e| e.to_string())?,
        );

    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, csrf) = client
        .authorize_url(CsrfToken::new_random)
        .add_scopes(SCOPES.iter().map(|s| Scope::new(s.to_string())))
        .set_pkce_challenge(challenge)
        // 이 둘이 없으면 리프레시 토큰을 안 준다
        .add_extra_param("access_type", "offline")
        .add_extra_param("prompt", "consent")
        .url();

    app.opener()
        .open_url(url.to_string(), None::<&str>)
        .map_err(|e| e.to_string())?;

    let expect = csrf.secret().clone();
    let code = tauri::async_runtime::spawn_blocking(move || wait_for_code(listener, &expect))
        .await
        .map_err(|e| e.to_string())??;

    let token = client
        .exchange_code(AuthorizationCode::new(code))
        .set_pkce_verifier(verifier)
        .request_async(&http()?)
        .await
        .map_err(|e| e.to_string())?;

    let refresh = token
        .refresh_token()
        .ok_or("리프레시 토큰을 받지 못했습니다")?;
    keyring_entry()?
        .set_password(refresh.secret())
        .map_err(|e| e.to_string())
}

/// 매번 리프레시로 액세스 토큰을 새로 받는다.
/// ponytail: 호출마다 왕복 한 번. 동기화가 잦아지면 만료시각까지 메모리에 캐시할 것
/// 프런트가 이 문구로 시작하는 오류를 보고 "계정 오류" 줄을 띄운다 (state/sync.svelte.ts와 같게)
const AUTH_LOST: &str = "구글 계정 연결이 끊겼습니다";

async fn access_token() -> Result<String, String> {
    let client_id = client_id().ok_or("빌드에 구글 자격증명이 없습니다 (src-tauri/google-client.json)")?;
    let refresh = load_refresh().ok_or("구글 계정이 연결되지 않았습니다")?;

    let client = BasicClient::new(ClientId::new(client_id))
        .set_client_secret(client_secret().ok_or("빌드에 구글 클라이언트 시크릿이 없습니다")?)
        .set_auth_uri(AuthUrl::new(AUTH_URL.to_string()).map_err(|e| e.to_string())?)
        .set_token_uri(TokenUrl::new(TOKEN_URL.to_string()).map_err(|e| e.to_string())?);

    let token = client
        .exchange_refresh_token(&RefreshToken::new(refresh))
        .request_async(&http()?)
        .await
        .map_err(|e| match e {
            // 권한 취소·비밀번호 변경 등으로 저장한 토큰이 죽었다. 네트워크 오류와 달리 다시 해도 안 된다
            RequestTokenError::ServerResponse(r) if *r.error() == BasicErrorResponseType::InvalidGrant => {
                format!("{AUTH_LOST}. 설정에서 다시 연결해 주세요")
            }
            e => e.to_string(),
        })?;
    Ok(token.access_token().secret().clone())
}

// ---------- API 공통 ----------

/// 토큰 달고 보내서 JSON으로 푼다. 실패하면 구글이 준 본문을 그대로 에러에 싣는다
/// (API 사용 설정이 꺼져 있다 같은 원인이 거기 적혀 온다).
async fn send_json<T: serde::de::DeserializeOwned>(
    req: reqwest::RequestBuilder,
    token: &str,
) -> Result<T, String> {
    let res = req.bearer_auth(token).send().await.map_err(|e| e.to_string())?;
    let status = res.status();
    let body = res.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("구글 API {status}: {body}"));
    }
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

async fn get_json<T: serde::de::DeserializeOwned>(
    http: &reqwest::Client,
    token: &str,
    url: &str,
    query: &[(&str, String)],
) -> Result<T, String> {
    send_json(http.get(url).query(query), token).await
}

/// reqwest의 json 기능은 oauth2가 켜주지 않아서 본문을 직접 싣는다
fn with_json(req: reqwest::RequestBuilder, body: serde_json::Value) -> reqwest::RequestBuilder {
    req.header("Content-Type", "application/json")
        .body(body.to_string())
}

fn enc(s: &str) -> String {
    percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string()
}

/// 로컬 id("gcal:<캘린더>:<일정>", "gtask:<목록>:<할 일>")를 그 항목의 API 주소로.
/// 캘린더 id(메일 주소)·목록 id·항목 id 어디에도 ':'는 안 들어간다.
fn item_url(id: &str) -> Result<String, String> {
    if let Some((cal, ev)) = id.strip_prefix("gcal:").and_then(|r| r.rsplit_once(':')) {
        Ok(format!(
            "https://www.googleapis.com/calendar/v3/calendars/{}/events/{}",
            enc(cal),
            enc(ev)
        ))
    } else if let Some((list, task)) = id.strip_prefix("gtask:").and_then(|r| r.split_once(':')) {
        Ok(format!(
            "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks/{}",
            enc(list),
            enc(task)
        ))
    } else {
        Err(format!("구글 항목이 아닙니다: {id}"))
    }
}

/// 구글에서 지운다. 이미 없으면(404, 410) 지운 것으로 친다 — 로컬에서도 지워야 하니까
#[tauri::command]
pub async fn google_delete(id: String) -> Result<(), String> {
    let url = item_url(&id)?;
    let token = access_token().await?;
    let res = http()?
        .delete(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = res.status();
    if status.is_success() || status.as_u16() == 404 || status.as_u16() == 410 {
        return Ok(());
    }
    let body = res.text().await.unwrap_or_default();
    Err(format!("구글 API {status}: {body}"))
}

/// 항목 하나를 구글이 주는 모양 그대로. 상세 화면이 장소·설명·참석자 등 DB에 안 둔 필드를 꺼내 쓴다
#[tauri::command]
pub async fn google_get(id: String) -> Result<serde_json::Value, String> {
    let url = item_url(&id)?;
    let token = access_token().await?;
    get_json(&http()?, &token, &url, &[]).await
}

/// 항목 일부를 고친다. body는 구글 API 필드 그대로 (일정: summary·start·end·location·description,
/// 할 일: title·due·notes). 반복 일정은 펼친 회차 id라 그 회차만 바뀐다
#[tauri::command]
pub async fn google_patch(id: String, body: serde_json::Value) -> Result<serde_json::Value, String> {
    let url = item_url(&id)?;
    let token = access_token().await?;
    send_json(with_json(http()?.patch(url), body), &token).await
}

// ---------- 캘린더 ----------

#[derive(Deserialize)]
struct GEvent {
    id: String,
    summary: Option<String>,
    status: Option<String>,
    start: Option<GTime>,
    end: Option<GTime>,
    /// 일정 우클릭으로 색을 고른 경우에만 온다 ("1"~"11")
    #[serde(rename = "colorId")]
    color_id: Option<String>,
}

/// colors.get — colorId → 색. 구글 캘린더 화면 이름으로는 1 라벤더, 2 세이지, 3 포도, 4 플라밍고,
/// 5 바나나, 6 귤, 7 공작, 8 흑연, 9 블루베리, 10 바질, 11 토마토
#[derive(Deserialize, Default)]
struct GColors {
    #[serde(default)]
    event: std::collections::HashMap<String, GColor>,
}

#[derive(Deserialize)]
struct GColor {
    background: String,
}

#[derive(Deserialize)]
struct GTime {
    /// 종일 일정은 date("2026-09-17"), 시간 있는 일정은 dateTime(RFC3339)
    date: Option<String>,
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
}

#[derive(Serialize)]
pub struct RemoteEvent {
    pub id: String,
    /// 소속 캘린더 id ("gcal:<캘린더 id>")
    pub calendar: String,
    pub title: String,
    /// RFC3339 또는 YYYY-MM-DD. 로컬 시각 변환은 Date를 가진 프런트에서 한다
    pub start: String,
    pub end: Option<String>,
    #[serde(rename = "allDay")]
    pub all_day: bool,
    /// 일정에 따로 지정한 색. 없으면 캘린더 색을 쓴다
    pub color: Option<String>,
}

/// 구글 목록 응답 공통 모양 (일정, 할 일 목록, 할 일 전부 이 형태로 온다)
#[derive(Deserialize)]
struct Paged<T> {
    // 그냥 default면 serde가 T: Default를 요구한다. 빈 Vec만 있으면 됨
    #[serde(default = "Vec::new")]
    items: Vec<T>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct GCalendarListEntry {
    id: String,
    summary: Option<String>,
    #[serde(rename = "summaryOverride")]
    summary_override: Option<String>,
    #[serde(rename = "backgroundColor")]
    background_color: Option<String>,
    /// 구글 캘린더 화면에서 체크해 둔(보이는) 캘린더
    selected: Option<bool>,
    /// 구글 캘린더 목록에서 아예 숨긴 캘린더
    hidden: Option<bool>,
    /// owner·writer만 고칠 수 있다. reader·freeBusyReader는 구독·생일 같은 읽기 전용
    #[serde(rename = "accessRole")]
    access_role: Option<String>,
}

/// 달력에 색·이름을 붙일 단위. 구글 캘린더 하나, 할 일 목록 하나가 각각 하나.
#[derive(Serialize)]
pub struct RemoteCalendar {
    pub id: String,
    pub name: String,
    /// 할 일 목록은 구글이 색을 주지 않아서 None — 프런트가 정한다
    pub color: Option<String>,
    /// 처음 받을 때 꺼둘지. 그 뒤로는 사용자가 설정에서 고른 값이 DB에 남는다
    pub hidden: bool,
    /// 고칠 권한이 없는 캘린더 — 상세에서 수정·삭제 버튼을 숨긴다
    pub readonly: bool,
}

/// "대한민국의 휴일" 구독 캘린더 (ko.south_korea#holiday@…, en.south_korea.official#holiday@… 등).
/// 공휴일은 천문연구원 것을 쓰니 아예 안 받는다 — 구글 것은 명절 전날이 빠지는 해가 있다
fn is_kr_holiday(id: &str) -> bool {
    id.contains(".south_korea") && id.ends_with("#holiday@group.v.calendar.google.com")
}

/// 캘린더 목록 한 줄을 우리 모양으로. 구글에서 체크를 꺼 둔 것과 다른 나라 공휴일 구독 캘린더는
/// 꺼진 채로 시작한다
fn to_calendar(entry: GCalendarListEntry) -> RemoteCalendar {
    let hidden = !entry.selected.unwrap_or(true)
        || entry.hidden.unwrap_or(false)
        || entry.id.ends_with("#holiday@group.v.calendar.google.com");
    let readonly = !matches!(entry.access_role.as_deref(), Some("owner" | "writer"));
    RemoteCalendar {
        id: format!("gcal:{}", entry.id),
        name: entry
            .summary_override
            .or(entry.summary)
            .unwrap_or_else(|| "구글 캘린더".to_string()),
        color: entry.background_color,
        hidden,
        readonly,
    }
}

#[derive(Serialize)]
pub struct GoogleEvents {
    pub calendars: Vec<RemoteCalendar>,
    pub events: Vec<RemoteEvent>,
}

async fn primary_calendar(http: &reqwest::Client, token: &str) -> Result<RemoteCalendar, String> {
    let entry: GCalendarListEntry = get_json(
        http,
        token,
        "https://www.googleapis.com/calendar/v3/users/me/calendarList/primary",
        &[],
    )
    .await?;
    Ok(to_calendar(entry))
}

/// 취소됐거나 시작이 없는 일정은 None
fn to_remote_event(cal_id: &str, e: GEvent, palette: &GColors) -> Option<RemoteEvent> {
    if e.status.as_deref() == Some("cancelled") {
        return None;
    }
    let start = e.start?;
    let all_day = start.date.is_some();
    Some(RemoteEvent {
        id: format!("{cal_id}:{}", e.id),
        calendar: cal_id.to_string(),
        title: e.summary.unwrap_or_else(|| "(제목 없음)".to_string()),
        start: start.date_time.or(start.date)?,
        end: e.end.and_then(|t| t.date_time.or(t.date)),
        all_day,
        color: e
            .color_id
            .as_ref()
            .and_then(|id| palette.event.get(id))
            .map(|c| c.background.clone()),
    })
}

/// 기본 캘린더에 일정을 만든다. start/end는 종일이면 YYYY-MM-DD(end는 다음날), 아니면 RFC3339.
/// 동기화와 같은 모양으로 돌려줘서 프런트가 같은 변환을 쓴다.
#[tauri::command]
pub async fn google_add_event(
    title: String,
    start: String,
    end: String,
    all_day: bool,
    location: Option<String>,
    description: Option<String>,
    // 예: ["RRULE:FREQ=WEEKLY"]. 반복 일정은 시각 일정이면 timeZone이 있어야 구글이 받는다
    recurrence: Option<Vec<String>>,
    time_zone: Option<String>,
) -> Result<GoogleEvents, String> {
    let token = access_token().await?;
    let http = http()?;
    let time = |v: String| {
        if all_day {
            serde_json::json!({ "date": v })
        } else {
            match &time_zone {
                Some(tz) => serde_json::json!({ "dateTime": v, "timeZone": tz }),
                None => serde_json::json!({ "dateTime": v }),
            }
        }
    };
    let mut body = serde_json::json!({ "summary": title, "start": time(start), "end": time(end) });
    // 빈 칸은 안 보낸다
    if let Some(v) = location.filter(|v| !v.is_empty()) {
        body["location"] = v.into();
    }
    if let Some(v) = description.filter(|v| !v.is_empty()) {
        body["description"] = v.into();
    }
    if let Some(r) = recurrence.filter(|r| !r.is_empty()) {
        body["recurrence"] = r.into();
    }
    // 조회를 먼저 — 만든 뒤에 조회가 실패하면 구글엔 생겼는데 앱은 실패라 다시 눌러 두 개가 된다
    let calendar = primary_calendar(&http, &token).await?;
    let created: GEvent = send_json(with_json(http.post(EVENTS_URL), body), &token).await?;
    let event = to_remote_event(&calendar.id, created, &GColors::default())
        .ok_or("구글이 만든 일정을 돌려주지 않았습니다")?;
    Ok(GoogleEvents {
        calendars: vec![calendar],
        events: vec![event],
    })
}

/// 캘린더 하나의 time_min~time_max 일정. 반복 일정은 펼쳐서(singleEvents) 받는다.
async fn calendar_events(
    http: &reqwest::Client,
    token: &str,
    calendar: &RemoteCalendar,
    time_min: &str,
    time_max: &str,
    palette: &GColors,
) -> Result<Vec<RemoteEvent>, String> {
    let raw_id = calendar.id.strip_prefix("gcal:").unwrap_or(&calendar.id);
    let url = format!("https://www.googleapis.com/calendar/v3/calendars/{}/events", enc(raw_id));
    let mut out = Vec::new();
    let mut page: Option<String> = None;
    loop {
        let mut query = vec![
            ("timeMin", time_min.to_string()),
            ("timeMax", time_max.to_string()),
            ("singleEvents", "true".to_string()),
            ("orderBy", "startTime".to_string()),
            ("maxResults", "2500".to_string()),
        ];
        if let Some(p) = &page {
            query.push(("pageToken", p.clone()));
        }
        let parsed: Paged<GEvent> = get_json(http, token, &url, &query).await?;
        out.extend(
            parsed
                .items
                .into_iter()
                .filter_map(|e| to_remote_event(&calendar.id, e, palette)),
        );
        page = parsed.next_page_token;
        if page.is_none() {
            return Ok(out);
        }
    }
}

/// 캘린더 목록의 모든 캘린더에서 time_min~time_max 일정. 꺼 둔 캘린더도 받는다 —
/// 설정에서 다시 켜면 동기화를 기다리지 않고 바로 보이게. 캘린더 하나가 실패하면(권한 등)
/// 그 캘린더만 빼고 돌려준다 — 빠진 캘린더는 프런트가 갈아끼우지 않아서 예전 데이터가 남는다
#[tauri::command]
pub async fn google_events(time_min: String, time_max: String) -> Result<GoogleEvents, String> {
    let token = access_token().await?;
    let http = http()?;

    let palette: GColors = get_json(
        &http,
        &token,
        "https://www.googleapis.com/calendar/v3/colors",
        &[],
    )
    .await?;

    let mut entries = Vec::new();
    let mut page: Option<String> = None;
    loop {
        let mut query = vec![("maxResults", "250".to_string())];
        if let Some(p) = &page {
            query.push(("pageToken", p.clone()));
        }
        let parsed: Paged<GCalendarListEntry> = get_json(
            &http,
            &token,
            "https://www.googleapis.com/calendar/v3/users/me/calendarList",
            &query,
        )
        .await?;
        entries.extend(parsed.items);
        page = parsed.next_page_token;
        if page.is_none() {
            break;
        }
    }

    let mut calendars = Vec::new();
    let mut events = Vec::new();
    for calendar in entries.into_iter().filter(|e| !is_kr_holiday(&e.id)).map(to_calendar) {
        match calendar_events(&http, &token, &calendar, &time_min, &time_max, &palette).await {
            Ok(list) => {
                events.extend(list);
                calendars.push(calendar);
            }
            Err(e) => eprintln!("[google] {} 일정 못 받음: {e}", calendar.name),
        }
    }
    Ok(GoogleEvents { calendars, events })
}

// ---------- 할 일 ----------

const TASKLISTS_URL: &str = "https://tasks.googleapis.com/tasks/v1/users/@me/lists";

#[derive(Deserialize)]
struct GTaskList {
    id: String,
    title: Option<String>,
}

#[derive(Deserialize)]
struct GTask {
    id: String,
    title: Option<String>,
    /// "needsAction" | "completed"
    status: Option<String>,
    /// RFC3339 형식이지만 구글 할 일은 날짜만 의미가 있다 (시각 부분은 버려짐)
    due: Option<String>,
    #[serde(default)]
    deleted: bool,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct RemoteTask {
    pub id: String,
    /// 소속 할 일 목록의 캘린더 id ("gtask:<목록 id>")
    pub list: String,
    pub title: String,
    /// YYYY-MM-DD. 날짜만 넘겨야 시간대 때문에 하루 밀리지 않는다
    pub due: String,
    pub done: bool,
}

/// 달력에 놓을 수 없는 것(마감 없음, 삭제됨)은 None
fn to_remote_task(list_id: &str, t: GTask) -> Option<RemoteTask> {
    if t.deleted {
        return None;
    }
    let due = t.due?.get(..10)?.to_string();
    let title = t
        .title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "(제목 없음)".to_string());
    Some(RemoteTask {
        // 할 일 id는 목록 안에서만 유일하다고 보장되므로 목록 id를 붙인다
        id: format!("gtask:{list_id}:{}", t.id),
        list: format!("gtask:{list_id}"),
        title,
        due,
        done: t.status.as_deref() == Some("completed"),
    })
}

#[derive(Serialize)]
pub struct GoogleTasks {
    pub lists: Vec<RemoteCalendar>,
    pub tasks: Vec<RemoteTask>,
}

/// 모든 할 일 목록에서 마감일이 due_min 이상 due_max 미만인 할 일.
/// 완료된 것도 가져온다(달력에 지운 줄로 보이게). 마감 없는 할 일은 달력에 둘 곳이 없어 뺀다.
#[tauri::command]
pub async fn google_tasks(due_min: String, due_max: String) -> Result<GoogleTasks, String> {
    fetch_tasks(Some(due_min), due_max, true).await
}

/// 마감이 due_max 전인데 아직 안 한 할 일 전부 — 기간 제한 없이. 화면 "오늘"에 밀린 할 일로 보인다
#[tauri::command]
pub async fn google_overdue_tasks(due_max: String) -> Result<GoogleTasks, String> {
    fetch_tasks(None, due_max, false).await
}

async fn fetch_tasks(due_min: Option<String>, due_max: String, show_completed: bool) -> Result<GoogleTasks, String> {
    let token = access_token().await?;
    let http = http()?;

    let mut lists = Vec::new();
    let mut page: Option<String> = None;
    loop {
        let mut query = vec![("maxResults", "100".to_string())];
        if let Some(p) = &page {
            query.push(("pageToken", p.clone()));
        }
        let parsed: Paged<GTaskList> = get_json(&http, &token, TASKLISTS_URL, &query).await?;
        lists.extend(parsed.items);
        page = parsed.next_page_token;
        if page.is_none() {
            break;
        }
    }

    let mut out = Vec::new();
    for list in &lists {
        let url = format!(
            "https://tasks.googleapis.com/tasks/v1/lists/{}/tasks",
            percent_encoding::utf8_percent_encode(&list.id, percent_encoding::NON_ALPHANUMERIC)
        );
        let mut page: Option<String> = None;
        loop {
            let mut query = vec![
                ("dueMax", due_max.clone()),
                ("showCompleted", show_completed.to_string()),
                // 완료 후 "완료된 항목 지우기"를 하면 hidden이 된다. 이게 없으면 완료 항목이 대부분 빠진다
                ("showHidden", show_completed.to_string()),
                ("maxResults", "100".to_string()),
            ];
            if let Some(m) = &due_min {
                query.push(("dueMin", m.clone()));
            }
            if let Some(p) = &page {
                query.push(("pageToken", p.clone()));
            }
            let parsed: Paged<GTask> = get_json(&http, &token, &url, &query).await?;
            out.extend(parsed.items.into_iter().filter_map(|t| to_remote_task(&list.id, t)));
            page = parsed.next_page_token;
            if page.is_none() {
                break;
            }
        }
    }
    Ok(GoogleTasks {
        lists: lists.into_iter().map(list_calendar).collect(),
        tasks: out,
    })
}

fn list_calendar(l: GTaskList) -> RemoteCalendar {
    RemoteCalendar {
        id: format!("gtask:{}", l.id),
        name: l.title.unwrap_or_else(|| "할 일".to_string()),
        color: None,
        hidden: false,
        readonly: false,
    }
}

/// 기본 할 일 목록에 넣는다. due는 YYYY-MM-DD (구글은 날짜만 쓴다)
#[tauri::command]
pub async fn google_add_task(title: String, due: String, notes: Option<String>) -> Result<GoogleTasks, String> {
    let token = access_token().await?;
    let http = http()?;
    // 목록 id가 있어야 로컬 id를 동기화 때와 똑같이 만든다
    let list: GTaskList = get_json(&http, &token, &format!("{TASKLISTS_URL}/@default"), &[]).await?;
    let url = format!("https://tasks.googleapis.com/tasks/v1/lists/{}/tasks", enc(&list.id));
    let mut body = serde_json::json!({ "title": title, "due": format!("{due}T00:00:00.000Z") });
    if let Some(v) = notes.filter(|v| !v.is_empty()) {
        body["notes"] = v.into();
    }
    let created: GTask = send_json(with_json(http.post(url), body), &token).await?;
    let task = to_remote_task(&list.id, created).ok_or("구글이 만든 할 일을 돌려주지 않았습니다")?;
    Ok(GoogleTasks {
        lists: vec![list_calendar(list)],
        tasks: vec![task],
    })
}

#[tauri::command]
pub async fn google_set_done(id: String, done: bool) -> Result<(), String> {
    if !id.starts_with("gtask:") {
        return Err(format!("구글 할 일이 아닙니다: {id}"));
    }
    let url = item_url(&id)?;
    let token = access_token().await?;
    let status = if done { "completed" } else { "needsAction" };
    let _: serde_json::Value = send_json(
        with_json(http()?.patch(url), serde_json::json!({ "status": status })),
        &token,
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod calendar_tests {
    use super::{is_kr_holiday, to_calendar, GCalendarListEntry};

    fn entry(id: &str, selected: Option<bool>, hidden: Option<bool>) -> GCalendarListEntry {
        GCalendarListEntry {
            id: id.into(),
            summary: Some("이름".into()),
            summary_override: None,
            background_color: None,
            selected,
            hidden,
            access_role: Some("owner".into()),
        }
    }

    #[test]
    fn 읽기_전용() {
        let role = |r: Option<&str>| {
            let mut e = entry("x@group.calendar.google.com", None, None);
            e.access_role = r.map(Into::into);
            to_calendar(e).readonly
        };
        assert!(!role(Some("owner")) && !role(Some("writer")), "내 캘린더·편집 공유는 고칠 수 있음");
        assert!(role(Some("reader")) && role(Some("freeBusyReader")), "구독·생일은 읽기 전용");
        assert!(role(None), "권한을 모르면 버튼을 숨기는 쪽");
    }

    #[test]
    fn 처음_켜고_끄기() {
        assert!(!to_calendar(entry("me@gmail.com", Some(true), None)).hidden, "기본 캘린더는 켜짐");
        assert!(!to_calendar(entry("work@group.calendar.google.com", None, None)).hidden, "selected가 없으면 켜짐");
        assert!(to_calendar(entry("x@group.calendar.google.com", Some(false), None)).hidden, "구글에서 체크 끈 것");
        assert!(to_calendar(entry("y@group.calendar.google.com", Some(true), Some(true))).hidden, "목록에서 숨긴 것");
        assert!(
            to_calendar(entry("ko.japanese#holiday@group.v.calendar.google.com", Some(true), None)).hidden,
            "다른 나라 공휴일 구독은 꺼진 채로"
        );
        assert!(is_kr_holiday("ko.south_korea#holiday@group.v.calendar.google.com"));
        assert!(is_kr_holiday("en.south_korea.official#holiday@group.v.calendar.google.com"));
        assert!(!is_kr_holiday("ko.japanese#holiday@group.v.calendar.google.com"), "다른 나라는 받는다");
        assert!(!is_kr_holiday("me.south_korea@gmail.com"), "개인 캘린더는 받는다");
        assert_eq!(to_calendar(entry("me@gmail.com", None, None)).id, "gcal:me@gmail.com");
    }
}

#[cfg(test)]
mod tests {
    use super::wait_for_code;
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};

    /// 진짜 소켓으로 리다이렉트를 한 번 쏴본다
    fn redirect(path: &str, expect_state: &str) -> Result<String, String> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = expect_state.to_string();
        let handle = std::thread::spawn(move || wait_for_code(listener, &state));
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        s.flush().unwrap();
        handle.join().unwrap()
    }

    #[test]
    fn code_is_percent_decoded() {
        // 구글 code에는 %2F(/)가 들어온다
        let got = redirect("/?state=abc&code=4%2F0Ab_XyZ-1", "abc").unwrap();
        assert_eq!(got, "4/0Ab_XyZ-1");
    }

    #[test]
    fn wrong_state_is_rejected() {
        let err = redirect("/?state=attacker&code=zzz", "abc").unwrap_err();
        assert!(err.contains("state"), "{err}");
    }

    fn task(json: &str) -> super::GTask {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn task_due_keeps_date_only() {
        let t = task(r#"{"id":"t1","title":"월세","status":"needsAction","due":"2026-09-25T00:00:00.000Z"}"#);
        let r = super::to_remote_task("L1", t).unwrap();
        assert_eq!(r.due, "2026-09-25");
        assert_eq!(r.id, "gtask:L1:t1");
        assert_eq!(r.list, "gtask:L1");
        assert!(!r.done);
    }

    #[test]
    fn task_completed_and_untitled() {
        let t = task(r#"{"id":"t2","title":"  ","status":"completed","due":"2026-09-01T00:00:00.000Z"}"#);
        let r = super::to_remote_task("L1", t).unwrap();
        assert!(r.done);
        assert_eq!(r.title, "(제목 없음)");
    }

    #[test]
    fn task_without_due_or_deleted_is_skipped() {
        assert!(super::to_remote_task("L", task(r#"{"id":"a","title":"x"}"#)).is_none());
        let deleted = r#"{"id":"b","title":"x","due":"2026-09-01T00:00:00.000Z","deleted":true}"#;
        assert!(super::to_remote_task("L", task(deleted)).is_none());
    }

    #[test]
    fn item_url_from_local_id() {
        assert_eq!(
            super::item_url("gcal:me@gmail.com:abc_20260925T010000Z").unwrap(),
            "https://www.googleapis.com/calendar/v3/calendars/me%40gmail%2Ecom/events/abc%5F20260925T010000Z"
        );
        assert_eq!(
            super::item_url("gtask:L1:t1").unwrap(),
            "https://tasks.googleapis.com/tasks/v1/lists/L1/tasks/t1"
        );
        assert!(super::item_url("holiday:kr:2026-10-03").is_err());
        assert!(super::item_url("local-uuid").is_err());
    }

    #[test]
    fn google_error_is_surfaced() {
        let err = redirect("/?error=access_denied&state=abc", "abc").unwrap_err();
        assert!(err.contains("access_denied"), "{err}");
    }
}
