<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import MonthGrid from '$lib/components/MonthGrid.svelte';
  import Agenda from '$lib/components/Agenda.svelte';
  import ItemDetail from '$lib/components/ItemDetail.svelte';
  import Settings from '$lib/components/Settings.svelte';
  import ContextMenu, { type MenuState } from '$lib/components/ContextMenu.svelte';
  import { monthCells, coversDay, itemDays, LOCAL_CALENDAR, HOLIDAY_CALENDAR, type DayItem } from '$lib/calendar';
  import { saveItem, deleteItem, ITEMS_CHANGED } from '$lib/data/db';
  import { itemStore, loadItems } from '$lib/state/items.svelte';
  import { ensureHolidays } from '$lib/data/holidays';
  import { prefs } from '$lib/state/prefs.svelte';
  import { sync, useAutoSync } from '$lib/state/sync.svelte';
  import { addToGoogle, isGoogle, googleDelete, googleSetDone } from '$lib/data/google';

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
    if (!selected || !draft.trim() || adding) return;
    const [h, m] = draftTime ? draftTime.split(':').map(Number) : [0, 0];
    const when = new Date(selected.getFullYear(), selected.getMonth(), selected.getDate(), h, m);
    // 할 일은 시각 입력칸이 없어서 항상 종일, 일정은 시각을 비우면 종일
    const allDay = draftKind === 'task' || !draftTime;
    const base = { id: crypto.randomUUID(), title: draft, calendarId: LOCAL_CALENDAR, allDay };
    adding = true; // 구글 왕복 중에 Enter를 또 눌러 두 번 만들지 않게
    try {
      if (sync.status.connected) await addToGoogle(draftKind, draft.trim(), when, allDay);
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
      adding = false;
    }
  }
  let adding = $state(false);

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

  // ---- 구글 자동 동기화 (state/sync) ----
  useAutoSync(() => ({ from: winFrom, to: winTo }));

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
  let settings: ReturnType<typeof Settings>;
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

</script>

<svelte:window oncontextmenu={blockNativeMenu} />
<ContextMenu bind:menu />

<main class:syncing={sync.running}>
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

  {#if sync.authLost}
    <button class="err auth" onclick={() => settings.open()}>
      구글 계정에 오류가 발생했습니다. 일정이 최신이 아닐 수 있어요 — 눌러서 다시 연결
    </button>
  {/if}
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
      <button class="nav-item bottom" onclick={() => settings.open()}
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

  <Settings bind:this={settings} from={winFrom} to={winTo} />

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
                onchange={(e) => toggleDone(item, e.currentTarget)}
                aria-label="완료"
              />
            {/if}
            <span class:done={item.done}>{item.title}</span>
            {#if item.calendarId === HOLIDAY_CALENDAR}
              <span class="src">공휴일</span>
            {:else}
              {#if isGoogle(item)}<span class="src">구글</span>{/if}
              {#if !item.readonly}<button class="del" onclick={() => remove(item)} aria-label="삭제">✕</button>{/if}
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
        <button type="submit" disabled={adding}>추가</button>
      </form>
      {#if error}<p class="hint err">{error}</p>{/if}
      {#if !sync.status.connected}<p class="hint">구글에 연결하지 않아 이 컴퓨터에만 저장됩니다.</p>{/if}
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
  .err.auth {
    border: 0;
    padding: 0;
    background: none;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .err.auth:hover {
    text-decoration: underline;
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
