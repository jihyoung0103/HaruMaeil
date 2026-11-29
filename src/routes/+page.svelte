<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import MonthGrid from '$lib/MonthGrid.svelte';
  import Agenda from '$lib/Agenda.svelte';
  import About from '$lib/About.svelte';
  import ItemDetail from '$lib/ItemDetail.svelte';
  import ContextMenu, { type MenuState } from '$lib/ContextMenu.svelte';
  import {
    monthCells,
    coversDay,
    itemDays,
    LOCAL_CALENDAR,
    HOLIDAY_CALENDAR,
    type Calendar,
    type DayItem,
    type WeekStart
  } from '$lib/calendar';
  import { saveItem, deleteItem, listCalendars, setCalendarHidden, ITEMS_CHANGED } from '$lib/db';
  import { itemStore, loadItems } from '$lib/items.svelte';
  import { ensureHolidays } from '$lib/holidays';
  import { prefs, setWeekStart } from '$lib/prefs.svelte';
  import {
    googleStatus,
    googleConnect,
    googleDisconnect,
    syncGoogle,
    addToGoogle,
    isGoogle,
    googleDelete,
    googleSetDone,
    type GoogleStatus
  } from '$lib/google';

  const now = new Date();
  let year = $state(now.getFullYear());
  let month = $state(now.getMonth() + 1);

  let selected = $state<Date | null>(null);
  let error = $state('');
  let holidayError = $state('');

  // 격자가 그리는 42칸. 주 시작 요일에 따라 앞뒤 하루씩 달라진다
  const cells = $derived(monthCells(year, month, prefs.weekStart));

  let draft = $state('');
  let draftKind = $state<'event' | 'task'>('event');
  let draftTime = $state('');

  // 읽는 구간: 보고 있는 달 앞뒤 3개월. 격자 42칸도 이 안에 든다. 오른쪽 일정 목록이 이 구간을
  // 스크롤하다 다른 달로 넘어가면 달이 바뀌고 구간도 따라 옮겨간다
  const winFrom = $derived(new Date(year, month - 1 - 3, 1));
  const winTo = $derived(new Date(year, month + 3, 0));
  // 실제로 읽어 둔 구간 — 일정 목록은 이걸 그린다 (읽기 전에 그리면 비어 보인다)
  let loaded = $state<{ from: Date; to: Date } | null>(null);

  async function reload() {
    const from = winFrom;
    const to = winTo;
    try {
      await loadItems(from, to);
      loaded = { from, to };
      error = '';
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    reload();
    // 공휴일은 구글 연결과 상관없이 받는다
    ensureHolidays(winFrom, winTo).then(
      () => (holidayError = ''),
      (e) => (holidayError = String(e))
    );
  });

  // 다른 창(위젯)이 쓰거나 내가 쓰거나, 바뀌면 다시 읽는다
  $effect(() => {
    const un = listen(ITEMS_CHANGED, reload);
    return () => void un.then((f) => f());
  });

  // 여러 날 일정은 가운데 날짜를 눌러도 나온다
  const dayItems = $derived(
    selected ? itemStore.items.filter((i) => coversDay(i, selected!)) : []
  );

  // 구글에 연결돼 있으면 구글에 만들고, 아니면 이 컴퓨터에만 둔다
  async function add() {
    if (!selected || !draft.trim() || busy) return;
    const [h, m] = draftTime ? draftTime.split(':').map(Number) : [0, 0];
    const when = new Date(selected.getFullYear(), selected.getMonth(), selected.getDate(), h, m);
    // 할 일은 시각 입력칸이 없어서 항상 종일, 일정은 시각을 비우면 종일
    const allDay = draftKind === 'task' || !draftTime;
    const base = { id: crypto.randomUUID(), title: draft, calendarId: LOCAL_CALENDAR, allDay };
    busy = true; // 구글 왕복 중에 Enter를 또 눌러 두 번 만들지 않게
    try {
      if (gs.connected) await addToGoogle(draftKind, draft.trim(), when, allDay);
      else
        await saveItem(
          draftKind === 'task'
            ? { ...base, kind: 'task', due: when, done: false }
            : { ...base, kind: 'event', start: when }
        );
      draft = '';
      draftTime = '';
      dayDlg.close();
    } catch (e) {
      // 구글에 못 만들었으면 로컬에도 안 넣는다. 입력은 남겨둬서 다시 누르면 된다
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function toggleDone(item: DayItem) {
    try {
      if (isGoogle(item)) await googleSetDone(item.id, !item.done);
      await saveItem({ ...item, done: !item.done });
    } catch (e) {
      error = String(e);
    }
  }

  async function remove(item: DayItem) {
    // 구글 쪽은 실제 계정에서 지워지니 한 번 묻는다
    if (isGoogle(item) && !confirm(`'${item.title}'을(를) 구글에서도 지웁니다.`)) return;
    try {
      if (isGoogle(item)) await googleDelete(item.id);
      await deleteItem(item.id);
    } catch (e) {
      error = String(e);
    }
  }

  // 헤더로 달을 옮기면 일정 목록도 그리로 스크롤. 처음엔 오늘
  let jump = $state<{ to: Date }>({ to: new Date(now.getFullYear(), now.getMonth(), now.getDate()) });

  function moveMonth(delta: number) {
    const d = new Date(year, month - 1 + delta, 1);
    year = d.getFullYear();
    month = d.getMonth() + 1;
    jump = { to: d };
  }

  function goToday() {
    const d = new Date();
    year = d.getFullYear();
    month = d.getMonth() + 1;
    jump = { to: new Date(d.getFullYear(), d.getMonth(), d.getDate()) };
  }

  // 일정 목록 맨 위에 걸린 날 — 격자에 옅게 표시하고, 다른 달로 넘어가면 격자도 그 달로
  let focused = $state<Date | null>(null);
  function followAgenda(y: number, m: number, day: Date | null) {
    focused = day;
    if (y !== year || m !== month) {
      year = y;
      month = m;
    }
  }

  // ---- 구글 연동 ----
  let gs = $state<GoogleStatus>({ hasClientId: false, connected: false });
  let googleMsg = $state('');
  let busy = $state(false);

  const refreshStatus = async () => (gs = await googleStatus());
  $effect(() => void refreshStatus());

  async function run(label: string, fn: () => Promise<string>) {
    busy = true;
    googleMsg = `${label} 중…`;
    try {
      googleMsg = await fn();
    } catch (e) {
      googleMsg = String(e);
    }
    await refreshStatus();
    busy = false;
  }

  // 마지막 동기화 — 앱을 다시 켜도 보이게 저장해둔다
  const LAST_SYNC = 'harumaeil.lastSync';
  type LastSync = { at: number; events: number; tasks: number };
  let lastSync = $state<LastSync | null>(
    (() => {
      try {
        return JSON.parse(localStorage.getItem(LAST_SYNC) ?? 'null');
      } catch {
        return null;
      }
    })()
  );
  function recordSync(n: { events: number; tasks: number } | null) {
    lastSync = n && { at: Date.now(), ...n };
    clock = Date.now();
    try {
      if (lastSync) localStorage.setItem(LAST_SYNC, JSON.stringify(lastSync));
      else localStorage.removeItem(LAST_SYNC);
    } catch {
      // 저장 못 해도 이번 실행에서는 보인다
    }
  }

  // "N분 전"이 시간이 지나면 저절로 바뀌게
  let clock = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (clock = Date.now()), 30_000);
    return () => clearInterval(t);
  });
  const rtf = new Intl.RelativeTimeFormat('ko', { numeric: 'auto' });
  function ago(at: number) {
    const s = (clock - at) / 1000;
    if (s < 60) return '방금';
    if (s < 3600) return rtf.format(-Math.floor(s / 60), 'minute');
    if (s < 86400) return rtf.format(-Math.floor(s / 3600), 'hour');
    return rtf.format(-Math.floor(s / 86400), 'day'); // 어제, 그저께, N일 전
  }

  // ---- 자동 동기화 (P1-4) ----
  // 달 단위로 언제 가져왔는지 기억해서, 최근 5분 안에 가져온 달은 건너뛴다 (달을 왔다 갔다 할 때)
  const FRESH = 5 * 60_000;
  const syncedAt = new Map<string, number>(); // 'YYYY-M' → 가져온 시각
  let queue: Promise<unknown> = Promise.resolve();
  // 도는 동안 띠와 목록 위로 빛이 지나간다 (스켈레톤 로더처럼, 단 내용은 그대로 보인 채로)
  let syncing = $state(false);

  /** from~to가 걸친 달 중 오래된 것만 가져온다. 한 번에 하나씩 — 겹치면 지우고 넣기가 꼬인다 */
  function syncMonths(from: Date, to: Date, force = false): Promise<void> {
    const job = queue.then(async () => {
      const months: Date[] = [];
      for (let d = new Date(from.getFullYear(), from.getMonth(), 1); d <= to; d = new Date(d.getFullYear(), d.getMonth() + 1, 1))
        months.push(d);
      const key = (d: Date) => `${d.getFullYear()}-${d.getMonth() + 1}`;
      // 앞에서 기다린 동기화가 이미 가져왔을 수 있어서 차례가 왔을 때 본다
      const stale = months.filter((d) => force || !(Date.now() - (syncedAt.get(key(d)) ?? 0) < FRESH));
      if (!stale.length) return;
      const a = stale[0];
      const b = stale[stale.length - 1];
      syncing = true;
      const t0 = Date.now();
      try {
        recordSync(await syncGoogle(a, new Date(b.getFullYear(), b.getMonth() + 1, 0)));
      } finally {
        // 금방 끝나면 깜빡이고 말아서 빛이 한 번은 다 지나가게 (애니메이션 1.3초)
        await new Promise((r) => setTimeout(r, Math.max(0, 1300 - (Date.now() - t0))));
        syncing = false;
      }
      const at = Date.now();
      for (const d of months) if (d >= a && d <= b) syncedAt.set(key(d), at);
    });
    queue = job.catch(() => {});
    return job;
  }

  // 자동은 실패해도 조용히 — 이전 데이터가 남아 있고 "마지막 동기화 N분 전"이 오래돼 보인다
  const autoSync = (from: Date, to: Date) =>
    syncMonths(from, to).catch((e) => console.warn('자동 동기화 실패', e));

  // 앱 켤 때(연결 확인되면) + 달 이동할 때. 빠르게 넘기면 멈추고 0.5초 뒤에만
  $effect(() => {
    if (!gs.connected) return;
    const from = winFrom;
    const to = winTo;
    const t = setTimeout(() => autoSync(from, to), 500);
    return () => clearTimeout(t);
  });

  // 켜둔 동안 15분마다 — 폰에서 바꾼 게 위젯에도 오게. 위젯은 이번 달을 보니 그 달도
  $effect(() => {
    if (!gs.connected) return;
    const t = setInterval(() => {
      autoSync(winFrom, winTo);
      const n = new Date();
      autoSync(new Date(n.getFullYear(), n.getMonth() - 1, 1), new Date(n.getFullYear(), n.getMonth() + 2, 0));
    }, 15 * 60_000);
    return () => clearInterval(t);
  });

  // 연결 직후 바로 한 번 가져온다. 안 그러면 연결했는데 화면이 그대로라 실패한 줄 안다
  const connect = () =>
    run('연결', async () => {
      await googleConnect();
      await syncMonths(winFrom, winTo, true);
      return '';
    });

  const disconnect = () =>
    run('해제', async () => {
      await googleDisconnect();
      syncedAt.clear();
      recordSync(null);
      return '연결을 해제했습니다.';
    });

  const sync = () =>
    run('동기화', async () => {
      await syncMonths(winFrom, winTo, true);
      return ''; // 결과는 "마지막 동기화" 줄이 보여준다
    });

  // ---- 양쪽 사이드바 ----
  // 열림 여부는 이 PC 화면 취향이라 localStorage면 충분. 처음엔 열어서 있다는 걸 보여준다
  const isOpen = (key: string) => {
    try {
      return localStorage.getItem(key) !== '0';
    } catch {
      return true;
    }
  };
  const remember = (key: string, open: boolean) => {
    try {
      localStorage.setItem(key, open ? '1' : '0');
    } catch {
      // 저장 못 해도 이번 실행에서는 유지된다
    }
  };
  let navOpen = $state(isOpen('harumaeil.navOpen'));
  let agendaOpen = $state(isOpen('harumaeil.agendaOpen'));
  function toggleNav() {
    navOpen = !navOpen;
    remember('harumaeil.navOpen', navOpen);
  }
  function toggleAgenda() {
    agendaOpen = !agendaOpen;
    remember('harumaeil.agendaOpen', agendaOpen);
  }

  // ---- 일정 상세 (오른쪽 사이드바를 덮는다) ----
  // id로 들고 있다가 원본에서 찾는다: 동기화로 객체가 바뀌어도 최신 내용, 지워지면 저절로 닫힘
  let detailId = $state<string | null>(null);
  const detailItem = $derived(detailId ? (itemStore.items.find((i) => i.id === detailId) ?? null) : null);
  function openItem(i: DayItem) {
    detailId = i.id;
    selected = itemDays(i)?.[0] ?? null; // 어느 날 일정인지 격자에 표시
    if (!agendaOpen) toggleAgenda();
  }

  // ---- 설정 팝업 ----
  // <dialog>를 쓰면 Esc로 닫기, 바깥 어둡게, 포커스 가두기가 브라우저 기본으로 따라온다
  let settings: HTMLDialogElement;
  // 캘린더 켜고 끄기 목록 — 설정을 열 때마다 DB에서 (동기화로 새 캘린더가 생겼을 수 있다)
  let calendars = $state<Calendar[]>([]);
  async function openSettings() {
    settings.showModal();
    calendars = await listCalendars().catch(() => calendars);
  }
  async function toggleCalendar(c: Calendar) {
    c.hidden = !c.hidden;
    try {
      await setCalendarHidden(c.id, c.hidden);
    } catch (e) {
      c.hidden = !c.hidden;
      error = String(e);
    }
  }
  const calendarKind = (id: string) =>
    id.startsWith('gtask:') ? '할 일' : id === HOLIDAY_CALENDAR ? '공휴일' : id === LOCAL_CALENDAR ? '이 컴퓨터' : '';
  // 그날 팝업 — 그날 항목 보기·지우기와 추가. 날짜 우클릭 메뉴에서 연다 (격자·일정 목록)
  let dayDlg: HTMLDialogElement;
  function openDay(d: Date, kind?: 'event' | 'task') {
    selected = d;
    if (kind) draftKind = kind;
    dayDlg.showModal();
  }

  // 날짜를 누르면 선택만 하고 오른쪽 목록을 그날로. 추가는 우클릭 메뉴에서
  function selectDay(d: Date) {
    selected = d;
    detailId = null;
    jump = { to: d };
  }

  // ---- 우클릭 메뉴 ----
  let menu = $state<MenuState | null>(null);
  function dayMenu(d: Date, e: MouseEvent) {
    selected = d; // 어느 날 메뉴인지 보이게
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: '일정 추가', icon: '\uE787', run: () => openDay(d, 'event') },
        { label: '할 일 추가', icon: '\uE73E', run: () => openDay(d, 'task') }
      ]
    };
  }
  // 나머지 곳에선 브라우저 기본 메뉴(뒤로·인쇄·검사)를 끈다. 입력칸은 복사·붙여넣기 때문에 두고,
  // Shift+우클릭은 개발 중 "검사"용으로 통과
  function blockNativeMenu(e: MouseEvent) {
    if (e.shiftKey || (e.target as Element).closest('input, textarea')) return;
    e.preventDefault();
  }

  // ---- 창 버튼 ----
  // 기본 타이틀 바를 껐으니 헤더가 대신한다. 최대화 상태에 따라 □/❐ 아이콘을 바꾼다
  const appWindow = getCurrentWindow();
  // 창은 숨긴 채 시작한다(tauri.conf). 크기 복원이 끝나고 첫 화면을 그린 다음에 보인다
  $effect(() => {
    requestAnimationFrame(() => requestAnimationFrame(() => void appWindow.show()));
  });
  let maximized = $state(false);
  $effect(() => {
    const check = async () => (maximized = await appWindow.isMaximized());
    check();
    const un = appWindow.onResized(check);
    return () => void un.then((f) => f());
  });

  // 위젯은 벽지 레이어에 있어 입력을 못 받는다. 옮기려면 잠깐 떼어내야 함
  let editingWidget = $state(false);
  let widgetError = $state('');
  let widgetOn = $state(true);
  $effect(() => void invoke<boolean>('widget_visible').then((v) => (widgetOn = v)));
  async function toggleWidget() {
    try {
      await invoke('widget_show', { on: !widgetOn });
      widgetOn = !widgetOn;
      widgetError = '';
    } catch (e) {
      widgetError = String(e);
    }
  }
  async function toggleWidgetEdit() {
    try {
      await invoke('widget_edit', { on: !editingWidget });
      editingWidget = !editingWidget;
      widgetError = '';
    } catch (e) {
      widgetError = String(e);
    }
  }
</script>

<svelte:window oncontextmenu={blockNativeMenu} />
<ContextMenu bind:menu />

<main class:syncing>
  <!-- 헤더가 타이틀 바를 겸한다: 빈 곳을 잡고 창 이동, 더블클릭으로 최대화.
       Tauri는 속성이 붙은 요소 자체를 잡았을 때만 끌기 때문에 제목에도 따로 붙인다 -->
  <header data-tauri-drag-region>
    <button class="icon" onclick={toggleNav} aria-label="메뉴" aria-expanded={navOpen}
      >&#xE700;</button
    >
    <button class="icon" onclick={() => moveMonth(-1)} aria-label="이전 달">&#xE76B;</button>
    <h1 data-tauri-drag-region>{year}년 {month}월</h1>
    <button class="icon" onclick={() => moveMonth(1)} aria-label="다음 달">&#xE76C;</button>
    <button class="today" onclick={goToday}>오늘</button>
    <button class="icon" onclick={toggleAgenda} aria-label="일정 목록" aria-expanded={agendaOpen}
      >&#xE90D;</button
    >

    <!-- 아이콘은 윈도우가 자기 창 버튼에 쓰는 글꼴 그대로 (Win11 Segoe Fluent Icons, Win10 Segoe MDL2 Assets) -->
    <div class="caption">
      <button onclick={() => appWindow.minimize()} aria-label="최소화">&#xE921;</button>
      <button onclick={() => appWindow.toggleMaximize()} aria-label={maximized ? '이전 크기로' : '최대화'}
        >{maximized ? '\uE923' : '\uE922'}</button
      >
      <button class="close" onclick={() => appWindow.close()} aria-label="닫기">&#xE8BB;</button>
    </div>
  </header>

  {#if error}<p class="err">{error}</p>{/if}
  {#if holidayError}<p class="err">공휴일: {holidayError}</p>{/if}

  <div class="body">
    <!-- 닫혀 있으면 폭 0 + visibility hidden이라 Tab으로도 안 들어간다 -->
    <nav class="nav" class:open={navOpen} aria-label="보기">
      <button class="nav-item active" aria-current="page"
        ><span class="glyph">&#xE787;</span>월간</button
      >
      <button class="nav-item" disabled title="준비 중"
        ><span class="glyph">&#xE8C0;</span>주간</button
      >
      <button class="nav-item bottom" onclick={openSettings}
        ><span class="glyph">&#xE713;</span>설정</button
      >
    </nav>
    <!-- 격자는 창 높이 안에 가둔다. 높이가 내용을 따라가면 막대 줄 수 계산이 스스로를 키운다 -->
    <div class="grid-wrap">
      <MonthGrid
        {year}
        {month}
        items={itemStore.items}
        {selected}
        {focused}
        weekStart={prefs.weekStart}
        onDayClick={selectDay}
        onDayMenu={dayMenu}
        onItemClick={openItem}
      />
    </div>
    <!-- 보고 있는 달의 일정 목록. 닫히는 방식은 왼쪽 사이드바와 같다 -->
    <aside class="panel-wrap" class:open={agendaOpen} aria-label="일정 목록">
      <!-- 상세를 열어도 목록은 그대로 두고 가리기만 한다 — 돌아왔을 때 스크롤 자리가 남게 -->
      <div class="layer" class:hidden={!!detailItem}>
        {#if loaded}
          <Agenda
            from={loaded.from}
            to={loaded.to}
            items={itemStore.items}
            {jump}
            onDayClick={selectDay}
            onDayMenu={dayMenu}
            onItemClick={openItem}
            onFocus={followAgenda}
          />
        {/if}
      </div>
      {#if detailItem}
        <div class="layer">
          <ItemDetail
            item={detailItem}
            onClose={() => (detailId = null)}
            onDelete={remove}
            onToggle={toggleDone}
          />
        </div>
      {/if}
    </aside>
  </div>

  <!-- 바깥(어두운 부분)을 누르면 닫는다. dialog 자체가 클릭 대상이면 바깥을 누른 것 -->
  <dialog
    class="settings"
    bind:this={settings}
    onclick={(e) => {
      if (e.target === settings) settings.close();
    }}
  >
    <div class="sheet">
      <div class="dlg-head">
        <h2>설정</h2>
        <button class="icon" onclick={() => settings.close()} aria-label="닫기">&#xE8BB;</button>
      </div>

      <section>
        <h3>표시</h3>
        <div class="field">
          주 시작 요일
          <!-- 둘 중 하나라 펼치는 목록 대신 바로 누르는 토글 -->
          <div class="seg" role="radiogroup" aria-label="주 시작 요일">
            {#each [[0, '일요일'], [1, '월요일']] as const as [v, name] (v)}
              <button
                role="radio"
                aria-checked={prefs.weekStart === v}
                class:on={prefs.weekStart === v}
                onclick={() => setWeekStart(v as WeekStart)}>{name}</button
              >
            {/each}
          </div>
        </div>
      </section>

      <section>
        <h3>
          구글 캘린더
          <span class="state"
            >{gs.connected ? '연결됨' : gs.hasClientId ? '연결 안 됨' : '설정 필요'}</span
          >
        </h3>

        {#if !gs.hasClientId}
          <p class="hint">
            이 빌드에 구글 자격증명이 없습니다. <code>src-tauri/google-client.json</code>을 넣고
            다시 빌드하세요.
          </p>
        {/if}

        <div class="row">
          <button onclick={connect} disabled={busy || !gs.hasClientId}>
            {gs.connected ? '다시 연결' : '연결하기'}
          </button>
          <button onclick={sync} disabled={busy || !gs.connected}>지금 새로고침</button>
          <button onclick={disconnect} disabled={busy || !gs.connected}>연결 해제</button>
        </div>

        {#if lastSync}
          <p class="hint">
            마지막 동기화: {ago(lastSync.at)} (일정 {lastSync.events}건, 할 일 {lastSync.tasks}건
            완료)
          </p>
        {/if}
        {#if googleMsg}<p class="hint">{googleMsg}</p>{/if}
      </section>

      <section>
        <h3>표시할 캘린더</h3>
        <ul class="cals">
          {#each calendars as c (c.id)}
            <li>
              <label>
                <span class="cal-name"
                  ><span class="dot" style:background={c.color}></span>{c.name}{#if calendarKind(c.id)}<span
                      class="state">{calendarKind(c.id)}</span
                    >{/if}</span
                >
                <input type="checkbox" checked={!c.hidden} onchange={() => toggleCalendar(c)} />
              </label>
            </li>
          {/each}
        </ul>
        <p class="hint">끈 캘린더는 달력과 위젯에서 빠집니다. 구글에서 체크를 꺼 둔 캘린더와 공휴일 구독 캘린더는 처음에 꺼져 있습니다.</p>
      </section>

      <section>
        <h3>위젯</h3>
        <label>
          바탕화면에 표시
          <!-- 위치 조정 중에 끄면 떼어낸 창이 숨은 채 남는다 -->
          <input
            type="checkbox"
            checked={widgetOn}
            disabled={editingWidget}
            onchange={(e) => {
              e.currentTarget.checked = widgetOn; // 실제 반영은 성공한 뒤 widgetOn이 바꾼다
              toggleWidget();
            }}
          />
        </label>
        <div class="row">
          <button class:editing={editingWidget} onclick={toggleWidgetEdit} disabled={!widgetOn}>
            {editingWidget ? '위치 저장' : '위치 조정'}
          </button>
        </div>
        <p class="hint">
          {editingWidget
            ? '바탕화면의 위젯을 끌어서 옮기고 모서리로 크기를 맞춘 뒤 저장하세요.'
            : '위젯은 평소 바탕화면 아이콘 뒤에 있어 클릭을 받지 않습니다. 옮기려면 잠깐 떼어냅니다.'}
        </p>
        {#if widgetError}<p class="hint err">{widgetError}</p>{/if}
      </section>

      <section>
        <h3>프로그램 정보</h3>
        <About />
      </section>
    </div>
  </dialog>

  <!-- 입력칸은 늘 그려둔다. 그래야 showModal이 autofocus를 찾아 바로 입력할 수 있다 -->
  <dialog
    class="day"
    bind:this={dayDlg}
    onclick={(e) => {
      if (e.target === dayDlg) dayDlg.close();
    }}
  >
    <div class="sheet">
      <div class="dlg-head">
        <h2>{selected ? `${selected.getMonth() + 1}월 ${selected.getDate()}일` : ''}</h2>
        <button class="icon" onclick={() => dayDlg.close()} aria-label="닫기">&#xE8BB;</button>
      </div>

      <ul>
        {#each dayItems as item (item.id)}
          <li>
            {#if item.kind === 'task'}
              <input
                type="checkbox"
                checked={item.done}
                onchange={() => toggleDone(item)}
                aria-label="완료"
              />
            {/if}
            <span class:done={item.done}>{item.title}</span>
            {#if item.calendarId === HOLIDAY_CALENDAR}
              <span class="src">공휴일</span>
            {:else}
              {#if isGoogle(item)}<span class="src">구글</span>{/if}
              <button class="del" onclick={() => remove(item)} aria-label="삭제">✕</button>
            {/if}
          </li>
        {:else}
          <li class="empty">없음</li>
        {/each}
      </ul>

      <form onsubmit={(e) => (e.preventDefault(), add())}>
        <select bind:value={draftKind}>
          <option value="event">일정</option>
          <option value="task">할 일</option>
        </select>
        {#if draftKind === 'event'}
          <input type="time" bind:value={draftTime} />
        {/if}
        <!-- svelte-ignore a11y_autofocus -->
        <input placeholder="제목" bind:value={draft} autofocus />
        <button type="submit" disabled={busy}>추가</button>
      </form>
      {#if error}<p class="hint err">{error}</p>{/if}
      {#if !gs.connected}<p class="hint">구글에 연결하지 않아 이 컴퓨터에만 저장됩니다.</p>{/if}
    </div>
  </dialog>
</main>

<style>
  /* 윈도우 11 Fluent 색. 창 바탕은 Mica(tauri.conf), 그 위 카드는 반투명 레이어 */
  :global(:root) {
    color-scheme: light dark;
    --layer: rgba(255, 255, 255, 0.5);
    --layer-solid: #fbfbfb;
    --stroke: rgba(0, 0, 0, 0.0578);
    --stroke-strong: rgba(0, 0, 0, 0.1622);
    --control: rgba(255, 255, 255, 0.7);
    --control-hover: rgba(249, 249, 249, 0.5);
    --subtle-hover: rgba(0, 0, 0, 0.0373);
    --text-2: rgba(0, 0, 0, 0.62);
    --accent: #005fb8;
    --on-accent: #fff;
    --danger: #c42b1c;
  }
  @media (prefers-color-scheme: dark) {
    :global(:root) {
      --layer: rgba(58, 58, 58, 0.3);
      --layer-solid: #2b2b2b;
      --stroke: rgba(255, 255, 255, 0.0698);
      --stroke-strong: rgba(255, 255, 255, 0.093);
      --control: rgba(255, 255, 255, 0.0605);
      --control-hover: rgba(255, 255, 255, 0.0837);
      --subtle-hover: rgba(255, 255, 255, 0.0605);
      --text-2: rgba(255, 255, 255, 0.79);
      --accent: #60cdff;
      --on-accent: #000;
      --danger: #ff99a4;
    }
  }
  :global(body) {
    margin: 0;
    /* Mica가 비쳐 보이게. shortcut: Mica 없는 윈도우 10에선 바탕화면이 비침, 지원하면 단색 대체 */
    background: transparent;
    font-size: 14px;
  }

  main {
    /* 격자·패널·팝업 공통 */
    --cell-bg: var(--layer);
    --grid-line: var(--stroke);
    --today: var(--accent);
    --on-today: var(--on-accent);
    --sel: var(--accent);
    padding: 0.75rem;
    height: 100vh;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
  }
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 0.75rem;
  }
  .grid-wrap {
    flex: 1;
    min-width: 0;
    overflow: auto;
    /* 기본 800×600 창에서도 6주가 스크롤 없이 들어가게 */
    --cell-min: 3.5rem;
  }

  /* 왼쪽 사이드바 — 펼치면 격자를 옆으로 밀어낸다 (클로드 앱처럼) */
  .nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex-shrink: 0;
    width: 0;
    /* 닫혔을 땐 .body의 gap도 같이 없앤다 */
    margin-right: -0.75rem;
    overflow: hidden;
    visibility: hidden;
    transition:
      width 0.15s ease,
      margin-right 0.15s ease,
      visibility 0.15s;
  }
  .nav.open {
    width: 10rem;
    margin-right: 0;
    visibility: visible;
  }
  .nav-item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    height: 36px;
    padding: 0 0.75rem;
    border: 0;
    background: none;
    text-align: left;
    white-space: nowrap;
  }
  .nav-item:hover:not(:disabled),
  .nav-item.active {
    background: var(--subtle-hover);
  }
  /* 지금 보고 있는 뷰 — 윈도우 11 탐색 메뉴처럼 왼쪽에 강조색 막대 */
  .nav-item.active::before {
    content: '';
    position: absolute;
    left: 0;
    top: 10px;
    bottom: 10px;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
  }
  .glyph {
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets', sans-serif;
    font-size: 16px;
  }
  .nav-item.bottom {
    margin-top: auto;
  }

  /* 오른쪽 일정 목록 — 왼쪽 사이드바처럼 폭으로 접는다 */
  .panel-wrap {
    flex-shrink: 0;
    min-height: 0;
    width: 0;
    margin-left: -0.75rem;
    overflow: hidden;
    visibility: hidden;
    background: var(--layer);
    border: 1px solid transparent;
    border-radius: 8px;
    box-sizing: border-box;
    transition:
      width 0.15s ease,
      margin-left 0.15s ease,
      visibility 0.15s;
  }
  .panel-wrap {
    position: relative;
  }
  .layer {
    position: absolute;
    inset: 0;
  }
  .layer.hidden {
    visibility: hidden;
  }
  .panel-wrap.open {
    width: 20rem;
    margin-left: 0;
    visibility: visible;
    border-color: var(--stroke);
  }
  /* 동기화 중 — 띠·목록 줄 위로 옅은 빛이 왼쪽에서 오른쪽으로 지나간다 */
  main.syncing :global(.bar),
  main.syncing :global(.agenda li) {
    background-image: linear-gradient(
      100deg,
      transparent 30%,
      color-mix(in srgb, CanvasText 16%, transparent) 50%,
      transparent 70%
    );
    background-size: 250% 100%;
    background-repeat: no-repeat;
    animation: shimmer 1.3s linear infinite;
  }
  @keyframes shimmer {
    from {
      background-position: 100% 0;
    }
    to {
      background-position: 0% 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    main.syncing :global(.bar),
    main.syncing :global(.agenda li) {
      animation: none;
      background-image: none;
      opacity: 0.6;
    }
  }
  .grid-wrap :global(.grid) {
    border-radius: 8px;
    overflow: hidden;
  }

  header {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    height: 2.75rem;
    /* 창 맨 위·오른쪽 끝까지 붙여서 창 버튼이 모서리에 오게 */
    margin: -0.75rem -0.75rem 0.5rem 0;
    flex-shrink: 0;
  }

  .caption {
    display: flex;
    align-self: stretch;
    margin-left: 0.4rem;
  }
  .caption button {
    width: 46px;
    height: auto;
    border: 0;
    border-radius: 0;
    padding: 0;
    background: none;
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets', sans-serif;
    font-size: 10px;
  }
  .caption button:hover:not(:disabled) {
    background: var(--subtle-hover);
  }
  .caption .close:hover:not(:disabled) {
    background: #c42b1c;
    color: #fff;
  }

  h1 {
    font-size: 1.25rem;
    font-weight: 600;
    margin: 0 0.4rem;
    font-variant-numeric: tabular-nums;
    /* 달마다 글자 폭이 달라(9월·12월) 옆 화살표가 움직이지 않게 가장 긴 폭으로 고정하고 가운데 */
    min-width: 6.4em;
    text-align: center;
  }

  /* Fluent 표준 컨트롤: 옅은 면 + 아래쪽이 조금 진한 테두리 */
  button,
  input,
  select {
    font: inherit;
    color: inherit;
    background: var(--control);
    border: 1px solid var(--stroke);
    border-bottom-color: var(--stroke-strong);
    border-radius: 4px;
    height: 32px;
    box-sizing: border-box;
    padding: 0 11px;
  }
  /* 펼친 목록은 배경을 따로 안 주면 흰 바탕이라 흰 글자가 안 보인다 */
  option {
    background: var(--layer-solid);
    color: inherit;
  }
  /* 두세 개 중 하나를 고르는 토글 (Fluent 분할 버튼) */
  .seg {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    border: 1px solid var(--stroke);
    border-radius: 6px;
    background: var(--control);
  }
  .seg button {
    height: 28px;
    border: 0;
    border-radius: 4px;
    background: none;
  }
  .seg button.on {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }
  .seg button.on:hover {
    background: var(--accent);
  }
  input:focus,
  select:focus {
    outline: none;
    border-bottom: 2px solid var(--accent);
  }
  button {
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: var(--control-hover);
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .today {
    margin-left: auto;
  }
  .editing {
    border-color: var(--danger);
    color: var(--danger);
  }

  /* 아이콘만 있는 버튼(달 이동, 톱니, 닫기) — 평소엔 면 없이, 올리면 옅게 */
  .icon {
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets', sans-serif;
    font-size: 14px;
    width: 32px;
    padding: 0;
    background: none;
    border-color: transparent;
  }
  .icon:hover:not(:disabled) {
    background: var(--subtle-hover);
  }

  dialog {
    width: min(28rem, 90vw);
    padding: 0;
    border: 1px solid var(--stroke);
    border-radius: 8px;
    background: var(--layer-solid);
    color: inherit;
    box-shadow: 0 8px 32px rgba(0, 0, 0, 0.28);
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.3);
  }
  .sheet {
    padding: 0.9rem 1rem 1.1rem;
  }
  .dlg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 0.4rem;
  }
  .dlg-head h2 {
    font-size: 1.15rem;
    font-weight: 600;
    margin: 0;
  }
  .settings section {
    padding-top: 0.8rem;
    margin-top: 0.8rem;
    border-top: 1px solid var(--stroke);
  }
  .settings h3 {
    display: flex;
    align-items: baseline;
    gap: 0.4rem;
    font-size: 0.9rem;
    margin: 0 0 0.5rem;
  }
  .settings .state {
    font-size: 0.78rem;
    font-weight: 400;
    opacity: 0.6;
  }
  .settings label,
  .settings .field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
  }
  .settings label + .row {
    margin-top: 0.5rem;
  }
  .cals {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.35rem;
  }
  .cal-name {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
  }
  .dot {
    flex-shrink: 0;
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .settings .row {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  .hint {
    margin: 0.4rem 0 0;
    color: var(--text-2);
    font-size: 12px;
    line-height: 1.5;
  }

  .err {
    margin: 0 0 0.5rem;
    color: var(--danger);
  }

  .day ul {
    list-style: none;
    margin: 0.4rem 0 0.8rem;
    padding: 0;
  }
  .day li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-height: 32px;
    padding: 0 0.4rem;
    border-radius: 4px;
  }
  .day li:hover {
    background: var(--subtle-hover);
  }
  .day li > span:first-of-type {
    flex: 1;
  }
  .empty {
    opacity: 0.5;
  }
  .done {
    text-decoration: line-through;
    opacity: 0.5;
  }
  .src {
    font-size: 12px;
    color: var(--text-2);
  }
  .del {
    width: 28px;
    height: 28px;
    padding: 0;
    border-color: transparent;
    background: none;
    color: var(--text-2);
  }
  .del:hover:not(:disabled) {
    color: var(--danger);
    background: var(--subtle-hover);
  }
  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    padding: 0;
    margin: 0;
    accent-color: var(--accent);
  }

  form {
    display: flex;
    gap: 0.4rem;
  }
  form input[placeholder='제목'] {
    flex: 1;
    min-width: 0;
  }
</style>
