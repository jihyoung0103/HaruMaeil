<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import MonthGrid, { SLIDE_MS } from '$lib/components/MonthGrid.svelte';
  import Agenda from '$lib/components/Agenda.svelte';
  import ItemDetail from '$lib/components/ItemDetail.svelte';
  import ItemForm, { type FormValue } from '$lib/components/ItemForm.svelte';
  import Settings from '$lib/components/Settings.svelte';
  import ContextMenu, { type MenuState } from '$lib/components/ContextMenu.svelte';
  import { monthCells, ymd, LOCAL_CALENDAR, type DayItem } from '$lib/calendar';
  import { saveItem, deleteItem, listOverdue, ITEMS_CHANGED } from '$lib/data/db';
  import { today } from '$lib/state/today.svelte';
  import { itemStore, loadItems } from '$lib/state/items.svelte';
  import { ensureHolidays } from '$lib/data/holidays';
  import { prefs } from '$lib/state/prefs.svelte';
  import { sync, syncMonths, useAutoSync } from '$lib/state/sync.svelte';
  import { update, hasUpdate, checkUpdate } from '$lib/state/update.svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { addToGoogle, isGoogle, googleDelete, googleSetDone } from '$lib/data/google';
  import logo from '../../src-tauri/icons/128x128.png';

  const now = new Date();
  let year = $state(now.getFullYear());
  let month = $state(now.getMonth() + 1);

  let error = $state('');
  let holidayError = $state('');

  // 격자가 그리는 42칸. 주 시작 요일에 따라 앞뒤 하루씩 달라진다
  const cells = $derived(monthCells(year, month, prefs.weekStart));

  // 읽는 구간: 보고 있는 달 앞뒤 3개월. 격자 42칸도 이 안에 든다. 오른쪽 일정 목록이 이 구간을
  // 스크롤하다 다른 달로 넘어가면 달이 바뀌고 구간도 따라 옮겨간다
  const winFrom = $derived(new Date(year, month - 1 - 3, 1));
  const winTo = $derived(new Date(year, month + 3, 0));
  // 실제로 읽어 둔 구간 — 일정 목록은 이걸 그린다 (읽기 전에 그리면 비어 보인다)
  let loaded = $state<{ from: Date; to: Date } | null>(null);

  // 마감 지난 안 한 할 일 — 일정 목록 "오늘" 맨 위에
  let overdue = $state<DayItem[]>([]);

  async function reload() {
    const from = winFrom;
    const to = winTo;
    const [y, m, d] = today.key.split('-').map(Number);
    try {
      await loadItems(from, to);
      overdue = await listOverdue(new Date(y, m - 1, d));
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

  // ---- 새 일정·할 일 (오른쪽 사이드바에 빈 폼) ----
  // 날짜 우클릭 메뉴에서 연다. 상세보다 위에 덮는다
  let creating = $state<{ kind: 'event' | 'task'; day: Date } | null>(null);
  function startCreate(kind: 'event' | 'task', d: Date) {
    detailId = null;
    creating = { kind, day: d };
    if (!agendaOpen) toggleAgenda();
  }
  // 제목만 쓰고 Enter면 그날 종일로 — '종일'을 끄면 시각은 9~10시로 채워져 있다
  const blank = (d: Date) => ({
    title: '',
    allDay: true,
    sd: ymd(d),
    st: '09:00',
    ed: ymd(d),
    et: '10:00',
    location: '',
    description: '',
    repeat: ''
  });

  // 구글에 연결돼 있으면 구글에 만들고, 아니면 이 컴퓨터에만 둔다.
  // 구글에 못 만들었으면 로컬에도 안 넣는다 — 폼이 오류를 보여주고 입력은 남겨둔다
  async function create(v: FormValue) {
    const kind = creating!.kind;
    if (sync.status.connected) {
      await addToGoogle(kind, v);
      // 구글은 반복 일정의 원본 하나만 돌려준다. 회차들은 다시 받아야 달력에 펼쳐진다
      if (v.repeat) await syncMonths(winFrom, winTo, true).catch(() => {});
    } else {
      const base = { id: crypto.randomUUID(), title: v.title, calendarId: LOCAL_CALENDAR, allDay: v.allDay };
      await saveItem(
        kind === 'task'
          ? { ...base, kind: 'task', due: v.start, done: false }
          : { ...base, kind: 'event', start: v.start, end: v.end }
      );
    }
    creating = null;
  }

  // box: 누른 체크박스. 브라우저가 먼저 체크를 바꿔 버려서, 실패하면 손으로 되돌린다
  async function toggleDone(item: DayItem, box?: HTMLInputElement) {
    try {
      if (isGoogle(item)) await googleSetDone(item.id, !item.done);
      await saveItem({ ...item, done: !item.done });
    } catch (e) {
      if (box) box.checked = !!item.done;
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

  /** 달력은 그 달로, 일정 목록은 그날로 */
  function goTo(d: Date) {
    year = d.getFullYear();
    month = d.getMonth() + 1;
    jump = { to: new Date(year, month - 1, d.getDate()) };
  }
  const moveMonth = (delta: number) => goTo(new Date(year, month - 1 + delta, 1));
  const goToday = () => goTo(new Date());

  // ---- 달력 위에서 휠 한 칸 = 한 달 ----
  // 터치패드는 작은 값이 연달아 오니 모아서 한 칸만큼 차면 넘긴다 (Agenda의 휠과 같은 기준)
  let wheelSum = 0;
  let wheelLock = 0;
  function wheelMonth(e: WheelEvent) {
    if (e.ctrlKey) return; // 확대·축소는 그대로
    const dy = e.deltaMode === 0 ? e.deltaY : e.deltaY * 40; // 줄 단위로 오면 px로
    const t = performance.now();
    if (t < wheelLock) {
      // 터치패드는 손을 떼도 1초쯤 작은 값이 더 온다 — 그게 끝날 때까지 기다린다
      if (Math.abs(dy) < 40) wheelLock = Math.max(wheelLock, t + 120);
      return;
    }
    wheelSum += dy;
    if (Math.abs(wheelSum) < 40) return;
    moveMonth(Math.sign(wheelSum));
    wheelSum = 0;
    wheelLock = t + SLIDE_MS;
  }

  // 일정 목록을 스크롤해 다른 달로 넘어가면 격자도 그 달로
  function followAgenda(y: number, m: number) {
    if (y !== year || m !== month) {
      year = y;
      month = m;
    }
  }

  // ---- 새 버전 확인: 켤 때, 켜둔 동안 하루마다 ----
  $effect(() => {
    checkUpdate();
    const t = setInterval(checkUpdate, 24 * 3600_000);
    return () => clearInterval(t);
  });

  // ---- 구글 자동 동기화 (state/sync) ----
  useAutoSync(() => ({ from: winFrom, to: winTo }));

  // ---- 오른쪽 사이드바 ----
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
  let agendaOpen = $state(isOpen('harumaeil.agendaOpen'));
  function toggleAgenda() {
    agendaOpen = !agendaOpen;
    remember('harumaeil.agendaOpen', agendaOpen);
  }

  // 폭도 같은 이유로 localStorage. 창이 좁으면 CSS가 창 절반까지로 다시 줄인다
  const AGENDA_W = 'harumaeil.agendaW';
  const AGENDA_MIN = 256;
  const AGENDA_MAX = 640;
  const clampW = (w: number) => Math.round(Math.min(AGENDA_MAX, Math.max(AGENDA_MIN, w)));
  let agendaW = $state(
    clampW(
      (() => {
        try {
          return Number(localStorage.getItem(AGENDA_W)) || 320;
        } catch {
          return 320;
        }
      })()
    )
  );
  let resizing = $state(false);
  function saveW() {
    try {
      localStorage.setItem(AGENDA_W, String(agendaW));
    } catch {
      // 저장 못 해도 이번 실행에서는 유지된다
    }
  }
  function startResize(e: PointerEvent) {
    e.preventDefault(); // 끄는 동안 글자가 선택되지 않게
    const el = e.currentTarget as HTMLElement;
    const right = el.parentElement!.getBoundingClientRect().right;
    el.setPointerCapture(e.pointerId);
    resizing = true;
    const move = (ev: PointerEvent) => (agendaW = clampW(right - ev.clientX));
    const end = () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('lostpointercapture', end);
      resizing = false;
      saveW();
    };
    el.addEventListener('pointermove', move);
    // 놓기·취소 모두 캡처가 풀리면서 온다
    el.addEventListener('lostpointercapture', end);
  }
  function resizeKey(e: KeyboardEvent) {
    const d = e.key === 'ArrowLeft' ? 16 : e.key === 'ArrowRight' ? -16 : 0;
    if (!d) return;
    e.preventDefault();
    agendaW = clampW(agendaW + d);
    saveW();
  }

  // ---- 일정 상세 (오른쪽 사이드바를 덮는다) ----
  // id로 들고 있다가 원본에서 찾는다: 동기화로 객체가 바뀌어도 최신 내용, 지워지면 저절로 닫힘
  let detailId = $state<string | null>(null);
  const detailItem = $derived(detailId ? (itemStore.items.find((i) => i.id === detailId) ?? null) : null);
  function openItem(i: DayItem) {
    creating = null;
    detailId = i.id;
    if (!agendaOpen) toggleAgenda();
  }
  // 목록에서 누르면 상세를 열면서 달력도 그날이 있는 달로
  function openFromAgenda(i: DayItem, day: Date) {
    openItem(i);
    goTo(day);
  }
  // ---- 설정 팝업 ----
  let settings: ReturnType<typeof Settings>;

  // 날짜를 누르면 오른쪽 목록을 그날로. 추가는 우클릭 메뉴에서. 격자엔 따로 표시하지 않는다 (테두리는 오늘만)
  function selectDay(d: Date) {
    detailId = null;
    creating = null;
    jump = { to: d };
  }

  // ---- 우클릭 메뉴 ----
  let menu = $state<MenuState | null>(null);
  function dayMenu(d: Date, e: MouseEvent) {
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: '일정 추가', icon: '\uE787', run: () => startCreate('event', d) },
        { label: '할 일 추가', icon: '\uE73E', run: () => startCreate('task', d) }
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
  // Mica는 윈도우 11(platformVersion 13 이상)부터. 그 아래면 불투명 바탕으로 (위 CSS no-mica)
  (navigator as any).userAgentData
    ?.getHighEntropyValues(['platformVersion'])
    .then((v: { platformVersion?: string }) => {
      if (parseInt(v.platformVersion ?? '13') < 13) document.documentElement.classList.add('no-mica');
    });
  // 창은 숨긴 채 시작한다(tauri.conf). 크기 복원이 끝나고 첫 화면을 그린 다음에 보인다.
  // 윈도우 시작 때 자동으로 켜졌으면 안 보인다 — 트레이·위젯만 (자동 동기화는 숨은 채로도 돈다)
  $effect(() => {
    invoke<boolean>('started_hidden').then((hidden) => {
      if (!hidden) requestAnimationFrame(() => requestAnimationFrame(() => void appWindow.show()));
    });
  });
  let maximized = $state(false);
  $effect(() => {
    const check = async () => (maximized = await appWindow.isMaximized());
    check();
    const un = appWindow.onResized(check);
    return () => void un.then((f) => f());
  });

</script>

<svelte:window oncontextmenu={blockNativeMenu} />
<ContextMenu bind:menu />

<main class:syncing={sync.running}>
  <!-- 헤더가 타이틀 바를 겸한다: 빈 곳을 잡고 창 이동, 더블클릭으로 최대화.
       Tauri는 속성이 붙은 요소 자체를 잡았을 때만 끌기 때문에 제목에도 따로 붙인다 -->
  <!-- [로고 이름] [제목] [버튼들] — 양옆 칸을 같은 폭으로 둬서 제목이 창 한가운데 온다 -->
  <header data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region><img src={logo} alt="" />HaruMaeil</div>
    <h1 data-tauri-drag-region>{year}년 {month}월</h1>
    <div class="tools" data-tauri-drag-region>
      <div class="nav" data-tauri-drag-region>
        <button class="icon" onclick={() => moveMonth(-1)} aria-label="이전 달" title="이전 달">&#xE70E;</button>
        <button class="today" onclick={goToday}>오늘</button>
        <button class="icon" onclick={() => moveMonth(1)} aria-label="다음 달" title="다음 달">&#xE70D;</button>
      </div>
      <button class="icon" onclick={() => settings.open()} aria-label="설정" title="설정">&#xE713;</button>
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
    </div>
  </header>

  {#if sync.authLost}
    <button class="err auth" onclick={() => settings.open('google')}>
      구글 계정에 오류가 발생했습니다. 일정이 최신이 아닐 수 있어요 — 눌러서 다시 연결
    </button>
  {/if}
  {#if hasUpdate()}
    <button class="notice" onclick={() => openUrl(update.latest!.url)}>
      새 버전 {update.latest!.version}이 나왔습니다 — 눌러서 받기
    </button>
  {/if}
  {#if error}<p class="err">{error}</p>{/if}
  {#if holidayError}<p class="err">공휴일: {holidayError}</p>{/if}

  <div class="body">
    <!-- 격자는 창 높이 안에 가둔다. 높이가 내용을 따라가면 막대 줄 수 계산이 스스로를 키운다 -->
    <div class="grid-wrap" onwheel={wheelMonth}>
      <MonthGrid
        {year}
        {month}
        items={itemStore.items}
        weekStart={prefs.weekStart}
        onDayClick={selectDay}
        onDayMenu={dayMenu}
        onItemClick={openItem}
      />
    </div>
    <!-- 보고 있는 달의 일정 목록. 닫히는 방식은 왼쪽 사이드바와 같다 -->
    <aside
      class="panel-wrap"
      class:open={agendaOpen}
      class:resizing
      style:--agenda-w="{agendaW}px"
      aria-label="일정 목록"
    >
      <!-- 왼쪽 가장자리를 끌어서 폭 조절. 키보드는 ←→.
           값이 있는 separator는 ARIA "창 분할" 패턴이라 포커스·키 입력을 받는 게 맞다 (svelte 검사는 정적 구분선으로 봄) -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="resize"
        role="separator"
        aria-orientation="vertical"
        aria-label="일정 목록 폭"
        aria-valuemin={AGENDA_MIN}
        aria-valuemax={AGENDA_MAX}
        aria-valuenow={agendaW}
        tabindex="0"
        onpointerdown={startResize}
        onkeydown={resizeKey}
      ></div>
      <!-- 상세를 열어도 목록은 그대로 두고 가리기만 한다 — 돌아왔을 때 스크롤 자리가 남게 -->
      <div class="layer" class:hidden={!!detailItem || !!creating}>
        {#if loaded}
          <Agenda
            from={loaded.from}
            to={loaded.to}
            items={itemStore.items}
            {overdue}
            {jump}
            onDayClick={selectDay}
            onDayMenu={dayMenu}
            onItemClick={openFromAgenda}
            onFocus={followAgenda}
          />
        {/if}
      </div>
      {#if creating}
        <!-- key: 다른 날·종류로 다시 열면 폼을 새로 (입력하던 값은 버린다) -->
        {#key creating}
          <div class="layer new">
            <div class="new-head">
              <button class="icon" onclick={() => (creating = null)} aria-label="목록으로" title="목록으로"
                >&#xE72B;</button
              >
              <h2>
                {creating.day.getMonth() + 1}월 {creating.day.getDate()}일 · 새 {creating.kind === 'task'
                  ? '할 일'
                  : '일정'}
              </h2>
            </div>
            <ItemForm
              kind={creating.kind}
              init={blank(creating.day)}
              extra={sync.status.connected}
              repeatable={sync.status.connected}
              note={sync.status.connected ? '' : '구글에 연결하지 않아 이 컴퓨터에만 저장됩니다.'}
              onSubmit={create}
              onCancel={() => (creating = null)}
            />
          </div>
        {/key}
      {:else if detailItem}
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

  <Settings bind:this={settings} from={winFrom} to={winTo} />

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
    /* Mica가 비쳐 보이게 */
    background: transparent;
    font-size: 14px;
  }
  /* 윈도우 10엔 Mica가 없어 투명 창 뒤로 바탕화면이 그대로 비친다 — Mica 기본색으로 칠한다 */
  :global(html.no-mica body) {
    background: #f3f3f3;
  }
  @media (prefers-color-scheme: dark) {
    :global(html.no-mica body) {
      background: #202020;
    }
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

  /* 오른쪽 일정 목록 — 폭으로 접는다. 펼치면 격자를 옆으로 밀어낸다 */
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
    width: min(var(--agenda-w), 50vw);
    margin-left: 0;
    visibility: visible;
    border-color: var(--stroke);
  }
  /* 끄는 동안엔 폭 애니메이션을 끈다 — 켜두면 손을 늦게 따라온다 */
  .panel-wrap.resizing {
    transition: none;
  }
  .resize {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 6px;
    z-index: 3;
    cursor: col-resize;
    touch-action: none;
    outline: none;
  }
  .resize:hover,
  .resize:focus-visible,
  .resizing .resize {
    box-shadow: inset 2px 0 var(--accent);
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
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    /* 윈도우 11 앱 제목줄 높이. 아래 여백을 따로 두지 않아야 창 위끝~달력 사이 정가운데에 선다 */
    height: 3rem;
    /* 창 맨 위·양옆 끝까지 붙여서 창 버튼이 모서리에, 제목이 창 한가운데 오게 */
    margin: -0.75rem -0.75rem 0;
    flex-shrink: 0;
  }
  /* 로고·이름 — 왼쪽 끝을 달력 테두리에 맞춘다 */
  .brand {
    display: flex;
    align-items: center;
    align-self: stretch;
    gap: 0.5rem;
    padding-left: 0.75rem;
    font-weight: 600;
  }
  .brand img {
    width: 20px;
    height: 20px;
    pointer-events: none; /* 그림을 잡아도 창이 끌리게 */
  }
  .tools {
    display: flex;
    align-items: center;
    align-self: stretch;
    justify-content: flex-end;
    gap: 0.5rem;
  }
  /* [˄ 오늘 ˅] 한 묶음. 설정 버튼과는 조금 띄운다 */
  .nav {
    display: flex;
    align-items: center;
    gap: 2px;
    margin-right: 0.5rem;
  }

  .caption {
    display: flex;
    align-self: stretch;
    margin-left: 0.5rem;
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
    /* 왼쪽 끝을 달력 테두리에 맞춘다 (윈도우 11 달력처럼 [제목 < >]) */
    margin: 0;
    font-variant-numeric: tabular-nums;
  }

  /* Fluent 표준 컨트롤: 옅은 면 + 아래쪽이 조금 진한 테두리 */
  button {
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

  /* 새 일정 폼 — 상세 화면과 같은 여백 */
  .new {
    overflow: auto;
    box-sizing: border-box;
    padding: 0.5rem 1rem 1rem;
    font-size: 14px;
  }
  .new-head {
    display: flex;
    align-items: center;
    gap: 0.25rem;
    margin: 0 -0.5rem 0.75rem;
  }
  .new h2 {
    margin: 0;
    font-size: 1rem;
    font-weight: 600;
  }

  .err {
    margin: 0 0 0.5rem;
    color: var(--danger);
  }
  .notice {
    margin: 0 0 0.5rem;
    color: var(--accent);
  }
  .err.auth,
  .notice {
    border: 0;
    padding: 0;
    background: none;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .err.auth:hover,
  .notice:hover {
    text-decoration: underline;
  }

</style>
