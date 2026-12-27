<script lang="ts">
  import { whenText, ymd, DEFAULT_COLOR, HOLIDAY_CALENDAR, type DayItem } from '$lib/calendar';
  import { googleGet, isGoogle, updateItem } from '$lib/data/google';
  import ItemForm, { type Fields, type FormValue } from './ItemForm.svelte';

  /** 오른쪽 사이드바의 일정 한 개 화면. 구글 항목은 DB에 없는 필드(장소·설명·참석자…)를 열 때 받아온다 */
  let {
    item,
    onClose,
    onDelete,
    onToggle
  }: {
    item: DayItem;
    onClose: () => void;
    onDelete: (i: DayItem) => void;
    onToggle: (i: DayItem, box?: HTMLInputElement) => void;
  } = $props();

  const holiday = $derived(item.calendarId === HOLIDAY_CALENDAR);
  const color = $derived(holiday ? '#e5534b' : (item.color ?? item.calendarColor ?? DEFAULT_COLOR));
  const source = $derived(
    holiday
      ? '공휴일'
      : !isGoogle(item)
        ? item.readonly
          ? item.calendarName
          : '이 컴퓨터에만 저장됨'
        : [item.kind === 'task' ? '구글 할 일' : '구글 캘린더', item.calendarName].filter(Boolean).join(' · ')
  );

  // 동기화하면 항목 객체가 새로 바뀐다. 객체째 보면 그때마다 다시 받고 수정 중인 입력이 날아가서
  // 값(문자열·불리언)으로 좁혀서 본다 — 값이 같으면 아래 효과가 다시 돌지 않는다
  const itemId = $derived(item.id);
  const google = $derived(isGoogle(item));

  // ---- 구글 원본 ----
  let raw = $state<Record<string, any> | null>(null);
  let loading = $state(false);
  let loadError = $state('');
  $effect(() => {
    const id = itemId;
    raw = null;
    loadError = '';
    if (!google) return;
    loading = true;
    let live = true;
    googleGet(id)
      .then((r) => live && (raw = r))
      .catch((e) => live && (loadError = String(e)))
      .finally(() => live && (loading = false));
    return () => (live = false);
  });

  // 구글 일정 설명은 HTML(링크·줄바꿈)로 온다. 글자만 꺼낸다 — DOMParser는 스크립트를 실행하지 않는다
  const plain = (html: string) =>
    new DOMParser().parseFromString(html.replace(/<br\s*\/?>/gi, '\n'), 'text/html').body.textContent ?? '';
  const description = $derived(
    raw ? (item.kind === 'task' ? (raw.notes ?? '') : plain(raw.description ?? '')) : ''
  );
  const video = $derived(
    raw?.hangoutLink ??
      raw?.conferenceData?.entryPoints?.find((p: any) => p.entryPointType === 'video')?.uri
  );
  const RSVP: Record<string, string> = {
    accepted: '수락',
    declined: '거절',
    tentative: '미정',
    needsAction: '응답 없음'
  };
  const reminders = $derived.by(() => {
    const r = raw?.reminders;
    if (!r) return '';
    if (r.useDefault) return '캘린더 기본 알림';
    const o: { minutes: number }[] = r.overrides ?? [];
    if (!o.length) return '알림 없음';
    const m = (n: number) => (n % 1440 === 0 ? `${n / 1440}일` : n % 60 === 0 ? `${n / 60}시간` : `${n}분`);
    return o.map((x) => `${m(x.minutes)} 전`).join(', ');
  });
  const stamp = (s?: string) =>
    s ? new Date(s).toLocaleString('ko', { dateStyle: 'medium', timeStyle: 'short' }) : '';

  // ---- 수정 ----
  let editing = $state<Fields | null>(null);
  // 화면이 다른 항목으로 바뀌면 수정은 접는다
  $effect(() => {
    void itemId;
    editing = null;
  });

  const hm = (d: Date) => `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;

  function startEdit() {
    const s = (item.start ?? item.due)!;
    // 종일 일정 끝은 다음날 자정(끝 제외)이라 화면엔 하루 빼서 마지막 날로
    const e = item.end
      ? item.allDay
        ? new Date(item.end.getFullYear(), item.end.getMonth(), item.end.getDate() - 1)
        : item.end
      : item.allDay
        ? s
        : new Date(s.getTime() + 3_600_000);
    editing = {
      title: item.title,
      allDay: item.allDay,
      sd: ymd(s),
      st: item.allDay ? '09:00' : hm(s),
      ed: ymd(e),
      et: item.allDay ? '10:00' : hm(e),
      location: raw?.location ?? '',
      description
    };
  }

  async function save(v: FormValue) {
    await updateItem(item, {
      ...v,
      // 바꾼 것만 보낸다 — 안 바꾼 설명을 다시 보내면 구글 쪽 서식(링크 등)이 날아간다
      location: raw && v.location !== (raw.location ?? '') ? v.location : undefined,
      description: raw && v.description !== description ? v.description : undefined
    });
    editing = null;
    if (raw) raw = await googleGet(item.id).catch(() => raw); // 바뀐 원본으로
  }
</script>

<div class="detail">
  <header>
    <button class="icon" onclick={onClose} aria-label="목록으로" title="목록으로">&#xE72B;</button>
    <span class="spacer"></span>
    {#if !holiday && !item.readonly && !editing}
      <!-- 원본을 받기 전에 열면 장소·설명 칸이 빈 채로 시작해서, 저장할 때 구글 쪽 값을 지운다 -->
      <button class="icon" onclick={startEdit} disabled={loading} aria-label="수정" title="수정">&#xE70F;</button>
      <button class="icon danger" onclick={() => onDelete(item)} aria-label="삭제" title="삭제">&#xE74D;</button>
    {/if}
  </header>

  {#if editing}
    <ItemForm
      kind={item.kind}
      init={editing}
      extra={!!raw}
      note={raw?.recurringEventId ? '반복 일정은 이 회차만 바뀝니다. 반복 전체를 바꾸려면 구글 캘린더에서 고치세요.' : ''}
      onSubmit={save}
      onCancel={() => (editing = null)}
    />
  {:else}
    <div class="head" style:--c={color}>
      <h2 class:done={item.done}>{item.title}</h2>
      {#if source}<p class="source">{source}</p>{/if}
    </div>

    <dl>
      <dt aria-label="시간">&#xE823;</dt>
      <dd>
        {whenText(item)}
        {#if raw?.recurringEventId}<span class="sub">반복 일정</span>{/if}
      </dd>

      {#if item.kind === 'task'}
        <dt aria-label="상태">&#xE73E;</dt>
        <dd>
          <label class="check">
            <input type="checkbox" checked={!!item.done} onchange={(e) => onToggle(item, e.currentTarget)} />
            {item.done ? '완료함' : '안 함'}
          </label>
          {#if raw?.completed}<span class="sub">{stamp(raw.completed)} 완료</span>{/if}
        </dd>
      {/if}

      {#if raw?.location}
        <dt aria-label="장소">&#xE707;</dt>
        <dd class="pre">{raw.location}</dd>
      {/if}
      {#if video}
        <dt aria-label="화상 회의">&#xE714;</dt>
        <dd><a href={video} target="_blank" rel="noreferrer">화상 회의 참가</a></dd>
      {/if}
      {#if description}
        <dt aria-label={item.kind === 'task' ? '메모' : '설명'}>&#xE8A5;</dt>
        <dd class="pre">{description}</dd>
      {/if}
      {#if raw?.attendees?.length}
        <dt aria-label="참석자">&#xE716;</dt>
        <dd>
          <ul class="people">
            {#each raw.attendees as p (p.email)}
              <li>
                <span class="who">{p.displayName ?? p.email}{p.organizer ? ' (주최)' : ''}</span>
                <span class="rsvp {p.responseStatus}">{RSVP[p.responseStatus] ?? ''}</span>
              </li>
            {/each}
          </ul>
        </dd>
      {/if}
      {#if reminders}
        <dt aria-label="알림">&#xEA8F;</dt>
        <dd>{reminders}</dd>
      {/if}
      {#if raw?.attachments?.length}
        <dt aria-label="첨부">&#xE723;</dt>
        <dd>
          {#each raw.attachments as a (a.fileUrl)}
            <a class="block" href={a.fileUrl} target="_blank" rel="noreferrer">{a.title}</a>
          {/each}
        </dd>
      {/if}
      {#if raw && (raw.visibility === 'private' || raw.transparency === 'transparent')}
        <dt aria-label="표시">&#xE72E;</dt>
        <dd>
          {[raw.visibility === 'private' && '비공개', raw.transparency === 'transparent' && '한가함으로 표시']
            .filter(Boolean)
            .join(' · ')}
        </dd>
      {/if}
    </dl>

    {#if loading}
      <!-- 원본 받는 동안 줄 자리만 -->
      <div class="skeleton" aria-label="불러오는 중"><span></span><span></span><span></span></div>
    {/if}
    {#if loadError}<p class="err">자세한 정보를 못 받았습니다: {loadError}</p>{/if}

    {#if raw}
      <footer>
        {#if raw.htmlLink || raw.webViewLink}
          <a href={raw.htmlLink ?? raw.webViewLink} target="_blank" rel="noreferrer"
            >구글 {item.kind === 'task' ? '할 일' : '캘린더'}에서 열기 <span class="glyph">&#xE8A7;</span></a
          >
        {/if}
        {#if raw.organizer && !raw.organizer.self}<p>만든 사람: {raw.organizer.displayName ?? raw.organizer.email}</p>{/if}
        {#if raw.created}<p>만든 날: {stamp(raw.created)}</p>{/if}
        {#if raw.updated}<p>마지막 수정: {stamp(raw.updated)}</p>{/if}
      </footer>
    {/if}
  {/if}
</div>

<style>
  .detail {
    height: 100%;
    overflow: auto;
    box-sizing: border-box;
    padding: 0.5rem 1rem 1rem;
    font-size: 14px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 2px;
    /* ← 화살표 글자가 아래 색 막대·아이콘과 같은 왼쪽 선에 오게 */
    margin: 0 -0.5rem 0.5rem;
  }
  .spacer {
    flex: 1;
  }
  button,
  input {
    font: inherit;
    color: inherit;
    box-sizing: border-box;
    border-radius: 4px;
  }
  button {
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--stroke);
    background: var(--control);
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: var(--control-hover);
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .icon {
    width: 32px;
    padding: 0;
    border-color: transparent;
    background: none;
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets', sans-serif;
    font-size: 15px;
  }
  .icon:hover:not(:disabled) {
    background: var(--subtle-hover);
  }
  .icon.danger:hover:not(:disabled) {
    color: var(--danger);
  }
  /* 제목 왼쪽에 일정 색 막대 */
  .head {
    position: relative;
    padding-left: 1rem;
    margin-bottom: 1rem;
  }
  .head::before {
    content: '';
    position: absolute;
    left: 0;
    top: 0.15rem;
    bottom: 0.15rem;
    width: 4px;
    border-radius: 2px;
    background: var(--c);
  }
  h2 {
    margin: 0;
    font-size: 1.35rem;
    font-weight: 700;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  h2.done {
    text-decoration: line-through;
    opacity: 0.6;
  }
  .source {
    margin: 0.25rem 0 0;
    font-size: 13px;
    color: var(--text-2);
  }

  /* 왼쪽 아이콘 + 오른쪽 내용 */
  dl {
    display: grid;
    grid-template-columns: 1.5rem 1fr;
    gap: 0.75rem 0.5rem;
    margin: 0;
  }
  dt {
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets', sans-serif;
    font-size: 15px;
    line-height: 1.45;
    color: var(--text-2);
  }
  dd {
    margin: 0;
    min-width: 0;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .pre {
    white-space: pre-wrap;
  }
  .sub {
    display: block;
    font-size: 12px;
    color: var(--text-2);
  }
  a {
    color: var(--accent);
    text-decoration: none;
  }
  a:hover {
    text-decoration: underline;
  }
  .block {
    display: block;
  }
  .people {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.25rem;
  }
  .people li {
    display: flex;
    gap: 0.5rem;
    justify-content: space-between;
  }
  .who {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rsvp {
    flex-shrink: 0;
    font-size: 12px;
    color: var(--text-2);
  }
  .rsvp.accepted {
    color: #3fb950;
  }
  .rsvp.declined {
    color: var(--danger);
  }

  footer {
    margin-top: 1.25rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--stroke);
    font-size: 12px;
    color: var(--text-2);
  }
  footer a {
    font-size: 13px;
  }
  .glyph {
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets', sans-serif;
    font-size: 11px;
    vertical-align: -1px;
  }
  footer p {
    margin: 0.25rem 0 0;
  }

  .skeleton {
    display: grid;
    gap: 0.5rem;
    margin-top: 0.75rem;
    padding-left: 2rem;
  }
  .skeleton span {
    height: 0.8rem;
    border-radius: 4px;
    background: linear-gradient(
      100deg,
      var(--control) 30%,
      color-mix(in srgb, CanvasText 14%, transparent) 50%,
      var(--control) 70%
    );
    background-size: 250% 100%;
    animation: shimmer 1.3s linear infinite;
  }
  .skeleton span:nth-child(2) {
    width: 80%;
  }
  .skeleton span:nth-child(3) {
    width: 55%;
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
    .skeleton span {
      animation: none;
    }
  }

  label.check {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .check input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
    margin: 0;
  }
  .err {
    margin: 0.5rem 0 0;
    font-size: 12px;
    color: var(--danger);
  }
</style>
