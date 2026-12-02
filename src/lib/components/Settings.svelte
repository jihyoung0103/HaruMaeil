<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import About from './About.svelte';
  import { HOLIDAY_CALENDAR, LOCAL_CALENDAR, type Calendar, type WeekStart } from '$lib/calendar';
  import { listCalendars, setCalendarHidden } from '$lib/data/db';
  import { prefs, setWeekStart } from '$lib/state/prefs.svelte';
  import { sync, syncMonths, connect, disconnect, refreshStatus } from '$lib/state/sync.svelte';
  import { update, hasUpdate, checkUpdate } from '$lib/state/update.svelte';

  /** 연결·새로고침 때 가져올 구간 — 메인 창이 보고 있는 달 앞뒤 */
  let { from, to }: { from: Date; to: Date } = $props();

  // <dialog>를 쓰면 Esc로 닫기, 바깥 어둡게, 포커스 가두기가 브라우저 기본으로 따라온다
  let dlg: HTMLDialogElement;

  // 캘린더 켜고 끄기 목록 — 열 때마다 DB에서 (동기화로 새 캘린더가 생겼을 수 있다)
  let calendars = $state<Calendar[]>([]);
  let calError = $state('');

  // 왼쪽 탭. 닫았다 열면 마지막 탭 그대로 — 계정 오류 줄처럼 특정 탭으로 열 수도 있다
  const TABS = [
    { id: 'general', label: '일반', icon: '\uE713' },
    { id: 'google', label: '구글 계정', icon: '\uE753' },
    { id: 'calendars', label: '캘린더', icon: '\uE787' },
    { id: 'widget', label: '위젯', icon: '\uE7F4' },
    { id: 'about', label: '정보', icon: '\uE946' }
  ] as const;
  type Tab = (typeof TABS)[number]['id'];
  let tab = $state<Tab>('general');

  export async function open(t?: Tab) {
    if (t) tab = t;
    dlg.showModal();
    calendars = await listCalendars().catch(() => calendars);
  }
  async function toggleCalendar(c: Calendar) {
    c.hidden = !c.hidden;
    try {
      await setCalendarHidden(c.id, c.hidden);
      calError = '';
    } catch (e) {
      c.hidden = !c.hidden;
      calError = String(e);
    }
  }
  const calendarKind = (id: string) =>
    id.startsWith('gtask:') ? '할 일' : id === HOLIDAY_CALENDAR ? '공휴일' : id === LOCAL_CALENDAR ? '이 컴퓨터' : '';

  // ---- 구글 연동 ----
  let busy = $state(false);
  let googleMsg = $state('');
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
  const onConnect = () => run('연결', async () => (await connect(from, to), ''));
  const onDisconnect = () => run('해제', async () => (await disconnect(), '연결을 해제했습니다.'));
  // 결과는 "마지막 동기화" 줄이 보여준다
  const onRefresh = () => run('동기화', async () => (await syncMonths(from, to, true), ''));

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

  // ---- 윈도우 시작 시 자동 실행 ----
  let autostart = $state(false);
  let autostartError = $state('');
  $effect(() => void invoke<boolean>('autostart_get').then((v) => (autostart = v)).catch(() => {}));
  async function toggleAutostart(box: HTMLInputElement) {
    box.checked = autostart; // 실제 반영은 성공한 뒤
    try {
      await invoke('autostart_set', { on: !autostart });
      autostart = !autostart;
      autostartError = '';
    } catch (e) {
      autostartError = String(e);
    }
  }

  // ---- 위젯 ----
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

<!-- 바깥(어두운 부분)을 누르면 닫는다. dialog 자체가 클릭 대상이면 바깥을 누른 것 -->
<dialog
  bind:this={dlg}
  onclick={(e) => {
    if (e.target === dlg) dlg.close();
  }}
>
  <div class="sheet">
    <nav aria-label="설정 분류">
      <h2>설정</h2>
      {#each TABS as t (t.id)}
        <button
          class="tab"
          class:on={tab === t.id}
          aria-current={tab === t.id ? 'page' : undefined}
          onclick={() => (tab = t.id)}
        >
          <span class="glyph" aria-hidden="true">{t.icon}</span>{t.label}
        </button>
      {/each}
    </nav>

    <div class="pane">
      <div class="pane-head">
        <h3>
          {TABS.find((t) => t.id === tab)?.label}
          {#if tab === 'google'}
            <span class="state"
              >{sync.status.connected ? '연결됨' : sync.status.hasClientId ? '연결 안 됨' : '설정 필요'}</span
            >
          {/if}
        </h3>
        <button class="icon" onclick={() => dlg.close()} aria-label="닫기">&#xE8BB;</button>
      </div>

      {#if tab === 'general'}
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
        <label class="gap">
          윈도우 시작 시 자동 실행
          <input type="checkbox" checked={autostart} onchange={(e) => toggleAutostart(e.currentTarget)} />
        </label>
        <p class="hint">켜 두면 로그인할 때 트레이와 위젯만 띄운 채 시작합니다. 창은 트레이 아이콘을 눌러 엽니다.</p>
        {#if autostartError}<p class="hint err">{autostartError}</p>{/if}
      {:else if tab === 'google'}
        {#if !sync.status.hasClientId}
          <p class="hint">
            이 빌드에 구글 자격증명이 없습니다. <code>src-tauri/google-client.json</code>을 넣고
            다시 빌드하세요.
          </p>
        {/if}
        {#if sync.authLost}
          <p class="hint err">구글 계정 연결이 끊겼습니다. '다시 연결'을 눌러 주세요.</p>
        {/if}

        <div class="row">
          <button onclick={onConnect} disabled={busy || !sync.status.hasClientId}>
            {sync.status.connected ? '다시 연결' : '연결하기'}
          </button>
          <button onclick={onRefresh} disabled={busy || !sync.status.connected}>지금 새로고침</button>
          <button onclick={onDisconnect} disabled={busy || !sync.status.connected}>연결 해제</button>
        </div>

        {#if sync.last}
          <p class="hint">
            마지막 동기화: {ago(sync.last.at)} (일정 {sync.last.events}건, 할 일 {sync.last.tasks}건
            완료)
          </p>
        {/if}
        {#if googleMsg}<p class="hint">{googleMsg}</p>{/if}
      {:else if tab === 'calendars'}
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
        <p class="hint">
          끈 캘린더는 달력과 위젯에서 빠집니다. 구글에서 체크를 꺼 둔 캘린더와 다른 나라 공휴일 캘린더는 처음에
          꺼져 있습니다.
        </p>
        {#if calError}<p class="hint err">{calError}</p>{/if}
      {:else if tab === 'widget'}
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
      {:else}
        <About />
        <div class="field gap">
          <span>
            {#if !update.checked}
              새 버전 확인 중…
            {:else if update.error}
              새 버전을 확인하지 못했습니다
            {:else if hasUpdate()}
              <a href={update.latest!.url} target="_blank" rel="noreferrer">새 버전 {update.latest!.version} 받기</a>
            {:else}
              최신 버전입니다
            {/if}
          </span>
          <button onclick={checkUpdate}>다시 확인</button>
        </div>
      {/if}
    </div>
  </div>
</dialog>

<style>
  /* shortcut: 컨트롤·팝업 공통 모양은 +page.svelte·ItemDetail과 같은 내용을 복사해 둠, 공통 CSS로 모을 때 같이 정리 */
  button,
  input {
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
  input[type='checkbox'] {
    width: 18px;
    height: 18px;
    padding: 0;
    margin: 0;
    accent-color: var(--accent);
  }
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
    width: min(42rem, 92vw);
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
  /* 왼쪽 탭 | 오른쪽 내용. 높이를 고정해 탭을 바꿔도 창 크기가 튀지 않게 */
  .sheet {
    display: grid;
    grid-template-columns: 10.5rem 1fr;
    height: min(30rem, 85vh);
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 0.9rem 0.5rem;
    background: color-mix(in srgb, CanvasText 4%, transparent);
    border-right: 1px solid var(--stroke);
  }
  nav h2 {
    font-size: 1.15rem;
    font-weight: 600;
    margin: 0 0.5rem 0.6rem;
  }
  .tab {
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
  .tab:hover:not(:disabled),
  .tab.on {
    background: var(--subtle-hover);
  }
  /* 지금 탭 — 윈도우 11 설정처럼 왼쪽에 강조색 막대 */
  .tab.on::before {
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
  .pane {
    min-width: 0;
    overflow: auto;
    padding: 0.7rem 1rem 1.1rem 1.25rem;
  }
  .pane-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0 -0.4rem 0.6rem 0;
  }
  h3 {
    display: flex;
    align-items: baseline;
    gap: 0.4rem;
    font-size: 1rem;
    margin: 0;
  }
  .state {
    font-size: 0.78rem;
    font-weight: 400;
    opacity: 0.6;
  }
  label,
  .field {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
  }
  .gap {
    margin-top: 0.9rem;
  }
  label + .row {
    margin-top: 0.5rem;
  }
  .row {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  .editing {
    border-color: var(--danger);
    color: var(--danger);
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
</style>
