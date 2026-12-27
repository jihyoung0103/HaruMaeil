<script lang="ts">
  import { tick } from 'svelte';
  import {
    dayGroups,
    dayTimeText,
    itemDays,
    coversDay,
    daysLate,
    ymd,
    DEFAULT_COLOR,
    HOLIDAY_CALENDAR,
    type DayItem
  } from '$lib/calendar';
  import { today } from '$lib/state/today.svelte';

  /**
   * 일정 목록. from~to는 지금 DB에서 읽어 둔 구간이고, 스크롤해서 다른 달로 넘어가면 부모가
   * 달력 달을 바꾸고 구간을 옮겨 다시 읽는다 — 그래서 끝없이 이어진다. 앞에 내용이 끼어들어도
   * 브라우저 스크롤 고정(overflow-anchor)이 보던 자리를 지켜준다.
   */
  let {
    from,
    to,
    items,
    overdue = [],
    jump = null,
    onDayClick,
    onDayMenu,
    onItemClick,
    onFocus
  }: {
    from: Date;
    to: Date;
    items: DayItem[];
    /** 마감 지난 안 한 할 일 — "오늘" 맨 위에 "N일 지남"으로 */
    overdue?: DayItem[];
    /** 새 객체가 올 때마다 그 날짜(없으면 그 달 머리글)로 스크롤 */
    jump?: { to: Date } | null;
    onDayClick?: (d: Date) => void;
    onDayMenu?: (d: Date, e: MouseEvent) => void;
    /** day: 누른 줄의 날짜. 밀린 할 일은 "오늘"에 모여 있어도 원래 마감일 */
    onItemClick?: (i: DayItem, day: Date) => void;
    /** 목록 맨 위에 걸린 달과 날(달 머리글뿐이면 null) */
    onFocus?: (year: number, month: number) => void;
  } = $props();

  const DOW = ['일', '월', '화', '수', '목', '금', '토'];

  // 달마다 머리글 + 일정 있는 날. 묶음 안 순서는 사이드 패널과 같다 (공휴일 → 종일 → 할 일 → 시각순)
  const months = $derived.by(() => {
    const out: { y: number; m: number; days: { day: Date; rows: DayItem[] }[] }[] = [];
    for (let d = new Date(from.getFullYear(), from.getMonth(), 1); d <= to; d = new Date(d.getFullYear(), d.getMonth() + 1, 1)) {
      const y = d.getFullYear();
      const m = d.getMonth() + 1;
      const days = [];
      for (let i = 1; i <= new Date(y, m, 0).getDate(); i++) {
        const day = new Date(y, m - 1, i);
        const g = dayGroups(items, day);
        // 시각 있는 할 일은 tasks와 timed 양쪽에 같은 객체로 들어 있다 — 목록에선 한 번만
        const isToday = ymd(day) === today.key;
        // 여러 날 일정은 시작일에 한 번만. 진행 중이면 오늘에도 (시작일은 지나가서 안 보인다)
        const once = (i: DayItem) => isToday || itemDays(i)![0].getTime() === day.getTime();
        const rows = [
          ...(isToday ? overdue : []),
          ...g.holidays,
          ...g.allDay.filter(once),
          ...g.tasks.filter((t) => t.allDay),
          ...g.timed.filter(once)
        ];
        // 오늘은 비어 있어도 자리를 둔다 — 목록에서 지금이 어디인지 보이게
        if (rows.length || isToday) days.push({ day, rows });
      }
      out.push({ y, m, days });
    }
    return out;
  });

  const color = (i: DayItem) =>
    i.calendarId === HOLIDAY_CALENDAR ? '#e5534b' : (i.color ?? i.calendarColor ?? DEFAULT_COLOR);

  let box: HTMLDivElement;
  // 창은 숨긴 채 시작해서(+page) 처음엔 높이가 0이다. 그땐 스크롤해도 소용없어 높이가 생길 때까지 기다린다
  let height = $state(0);

  // ---- 맨 위에 걸린 날 알리기 ----
  let queued = false;
  function spy() {
    // 바로가기 스크롤이 끝나기 전 위치(목록 맨 앞)를 알리면 달력이 엉뚱한 달로 간다
    if (queued || pending) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      const top = box.getBoundingClientRect().top;
      const mon = [...box.querySelectorAll<HTMLElement>('.mon')].find(
        (e) => e.getBoundingClientRect().bottom > top + 1
      );
      if (mon) onFocus?.(+mon.dataset.y!, +mon.dataset.m!);
    });
  }

  // ---- 휠 한 칸 = 하루 ----
  // 기본 휠은 100px씩이라 날이 반쯤 걸친다. 다음(이전) 날 묶음의 맨 위로 딱 맞춘다.
  // 터치패드는 작은 값이 연달아 오니 모아서 한 칸만큼 차면 넘긴다
  let wheelSum = 0;
  function onWheel(e: WheelEvent) {
    if (e.ctrlKey) return; // 확대·축소는 그대로
    e.preventDefault();
    wheelSum += e.deltaMode === 0 ? e.deltaY : e.deltaY * 40; // 줄 단위로 오면 px로
    if (Math.abs(wheelSum) < 40) return;
    const down = wheelSum > 0;
    wheelSum = 0;
    const top = box.getBoundingClientRect().top;
    // 각 날이 맨 위(달 머리글 아래)에 오려면 얼마나 움직여야 하나 — scroll-margin-top이 그 머리글 몫
    const offs = [...box.querySelectorAll<HTMLElement>('section')].map(
      (s) => s.getBoundingClientRect().top - top - parseFloat(getComputedStyle(s).scrollMarginTop)
    );
    const d = down ? offs.find((o) => o > 1) : offs.findLast((o) => o < -1);
    if (d !== undefined) box.scrollBy({ top: d });
  }
  // passive로 붙으면 preventDefault가 안 먹어서 직접 붙인다
  $effect(() => {
    box.addEventListener('wheel', onWheel, { passive: false });
    return () => box.removeEventListener('wheel', onWheel);
  });

  // ---- 지정한 날로 스크롤 ----
  // 먼 달로 가면 그 달 데이터가 아직 안 읽혔을 수 있어서, 읽힌 구간에 들어올 때까지 기다렸다 한 번만 움직인다
  let pending = $state<Date | null>(null);
  $effect(() => {
    if (jump) pending = jump.to;
  });
  $effect(() => {
    const t = pending;
    if (!t || t < from || t > to || !height) return;
    // 그날 → 없으면 그날에 걸친 여러 날 일정이 있는 앞쪽 날 → 그 뒤 첫 날.
    // 그 달 안에서만 찾는다 — 앞 달로 가면 달력도 앞 달로 되돌아간다
    const days = months.find((m) => m.y === t.getFullYear() && m.m === t.getMonth() + 1)?.days ?? [];
    const hit =
      days.find((d) => d.day.getTime() === t.getTime()) ??
      days.findLast((d) => d.day < t && d.rows.some((i) => coversDay(i, t))) ??
      days.find((d) => d.day > t);
    tick().then(() => {
      // 목록이 다시 그려진 뒤에
      const mon = box.querySelector<HTMLElement>(`.mon[data-y="${t.getFullYear()}"][data-m="${t.getMonth() + 1}"]`);
      const sec = hit && mon?.querySelector<HTMLElement>(`section[data-t="${hit.day.getTime()}"]`);
      (sec ?? mon)?.scrollIntoView({ block: 'start' }); // 부드럽게 넘기면 지나가는 달마다 달력이 바뀐다
      // 스크롤 이벤트는 다음 프레임에 온다 — 그 뒤부터 맨 위 감지를 다시 켜고 지금 자리를 한 번 알린다
      requestAnimationFrame(() => {
        pending = null;
        spy();
      });
    });
  });
</script>

<div class="agenda" bind:this={box} bind:clientHeight={height} onscroll={spy}>
  {#each months as { y, m, days } (y * 100 + m)}
    <div class="mon" data-y={y} data-m={m}>
      <h3>{y}년 {m}월</h3>
      {#each days as { day, rows } (day.getTime())}
        {@const key = ymd(day)}
        {@const holiday = rows.some((r) => r.calendarId === HOLIDAY_CALENDAR)}
        <section class:past={key < today.key} class:now={key === today.key} data-t={day.getTime()}>
          <button
            class="date"
            class:today={key === today.key}
            class:red={day.getDay() === 0 || holiday}
            onclick={() => onDayClick?.(day)}
            oncontextmenu={(e) => {
              if (!onDayMenu) return;
              e.preventDefault();
              onDayMenu(day, e);
            }}
          >
            <span class="num">{day.getDate()}</span>
            <span class="dow">{DOW[day.getDay()]}</span>
          </button>
          <ul>
            {#each rows as i (i.id)}
              {@const isHoliday = i.calendarId === HOLIDAY_CALENDAR}
              {@const late = i.kind === 'task' && !i.done ? daysLate(i.due!, day) : 0}
              <li>
                <button
                  class="ev"
                  style:--c={color(i)}
                  class:done={i.done}
                  class:holiday={isHoliday}
                  onclick={() => onItemClick?.(i, late > 0 ? i.due! : day)}
                >
                  <span class="title">{i.title}</span>
                  <span class="meta" class:late={late > 0}
                    >{isHoliday ? '공휴일' : late > 0 ? `${late}일 지남` : dayTimeText(i, day)}</span
                  >
                </button>
              </li>
            {:else}
              <li class="none">일정 없음</li>
            {/each}
          </ul>
        </section>
      {:else}
        <p class="empty">일정 없음</p>
      {/each}
    </div>
  {/each}
</div>

<style>
  .agenda {
    height: 100%;
    overflow: auto;
    box-sizing: border-box;
    padding: 0 0.75rem 0.75rem;
  }
  /* 뒤쪽 달이 비어 목록이 짧아도 원하는 달이 맨 위까지 올라오게. 못 올라오면 위에 걸린 달을 알려서 달력이 되돌아간다 */
  .mon:last-child {
    min-height: 100%;
  }

  /* 달 머리글은 스크롤해도 위에 붙어 있다. 달 사이는 띄우고 머리글을 크게 해서 끊어 보이게 */
  .mon + .mon {
    margin-top: 1rem;
  }
  h3 {
    position: sticky;
    top: 0;
    z-index: 1;
    margin: 0 -0.75rem 0.25rem;
    padding: 0.75rem 1rem 0.5rem;
    font-size: 17px;
    font-weight: 700;
    background: var(--layer-solid, Canvas);
    border-bottom: 2px solid var(--stroke-strong, color-mix(in srgb, currentColor 25%, transparent));
  }

  /* 날짜 칸 줄 사이 구분선 대신 간격으로 */
  section {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 0.5rem;
    padding: 0.5rem 0;
    /* 바로가기로 스크롤할 때 달 머리글에 가리지 않게 */
    scroll-margin-top: 3.2rem;
  }
  .past {
    opacity: 0.5;
  }
  /* 오늘 — 왼쪽 강조색 선 + 옅은 면. 목록 양옆 여백까지 칠한다 */
  .now {
    margin: 0.25rem -0.75rem;
    padding: 0.5rem 0.75rem;
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .now::before {
    content: '';
    position: absolute;
    left: 0;
    top: 0.6rem;
    bottom: 0.6rem;
    width: 4px;
    border-radius: 2px;
    background: var(--accent);
  }

  /* 날짜를 우클릭하면 추가 메뉴 */
  .date {
    flex-shrink: 0;
    width: 2.9rem;
    padding: 0.25rem 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    line-height: 1;
    border-radius: 6px;
  }
  .date:hover {
    background: var(--subtle-hover);
  }
  .num {
    display: grid;
    place-items: center;
    width: 2.1rem;
    height: 2.1rem;
    border-radius: 999px;
    font-size: 1.35rem;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .dow {
    font-size: 12px;
    opacity: 0.7;
  }
  /* 오늘은 격자처럼 강조색 동그라미 */
  .today .num {
    background: var(--accent);
    color: var(--on-accent);
  }
  .today .dow {
    color: var(--accent);
    opacity: 1;
  }
  .red {
    color: #e5534b;
  }

  ul {
    flex: 1;
    min-width: 0;
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.5rem;
  }

  /* 일정 카드 — 일정 색을 옅게 깔고 왼쪽에 진한 막대 */
  .ev {
    position: relative;
    display: grid;
    gap: 2px;
    width: 100%;
    padding: 0.5rem 0.75rem 0.5rem 1rem;
    border: 0;
    border-radius: 8px;
    background: color-mix(in srgb, var(--c) 15%, transparent);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .ev::before {
    content: '';
    position: absolute;
    left: 0.4rem;
    top: 0.45rem;
    bottom: 0.45rem;
    width: 3px;
    border-radius: 2px;
    background: var(--c);
  }
  .ev:hover {
    background: color-mix(in srgb, var(--c) 24%, transparent);
  }
  .ev:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .title {
    font-size: 15px;
    font-weight: 600;
    line-height: 1.3;
    /* 길면 여러 줄로. 띄어쓰기에서 바꾸고, 한 단어가 칸보다 길 때만 중간에서 끊는다 */
    word-break: keep-all;
    overflow-wrap: anywhere;
  }
  .meta {
    font-size: 12.5px;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
  }
  .holiday .title {
    color: #ff7b72;
  }
  .done .title {
    text-decoration: line-through;
    opacity: 0.55;
  }
  .none {
    padding: 0.5rem 0.25rem;
    font-size: 14px;
    opacity: 0.5;
  }
  .meta.late {
    color: var(--danger, #c42b1c);
    font-weight: 600;
  }
  .empty {
    margin: 0.75rem 0.25rem;
    font-size: 15px;
    opacity: 0.45;
  }
</style>
