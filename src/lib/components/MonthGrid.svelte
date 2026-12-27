<script lang="ts" module>
  /** 달이 미끄러지는 시간 (ms) */
  export const SLIDE_MS = 250;
</script>

<script lang="ts">
  import { fly } from 'svelte/transition';
  import { prefersReducedMotion } from 'svelte/motion';
  import {
    monthCells,
    ymd,
    itemDate,
    layoutWeek,
    hiddenPerDay,
    hhmm,
    HOLIDAY_CALENDAR,
    DEFAULT_COLOR,
    type DayItem,
    type WeekStart
  } from '$lib/calendar';
  import { today } from '$lib/state/today.svelte';

  let {
    year,
    month,
    items = [],
    compact = false,
    weekStart = 0,
    onDayClick,
    onDayMenu,
    onItemClick
  }: {
    year: number;
    month: number;
    items?: DayItem[];
    compact?: boolean;
    weekStart?: WeekStart;
    onDayClick?: (date: Date) => void;
    /** 날짜 칸 우클릭 (띠 위에서 눌러도 그 아래 날짜로) */
    onDayMenu?: (date: Date, e: MouseEvent) => void;
    /** 있으면 띠를 누를 수 있다 (위젯은 보기 전용이라 안 넘긴다) */
    onItemClick?: (item: DayItem) => void;
  } = $props();

  const NAMES = ['일', '월', '화', '수', '목', '금', '토'];
  const weekdays = $derived(Array.from({ length: 7 }, (_, i) => (i + weekStart) % 7));

  // 한 주 줄에 막대가 몇 줄 들어가는지 — 주 줄 높이, 날짜 숫자 자리, 막대 한 줄 높이를 실제로 잰다.
  // 글자 크기가 폭(cqw)에 따라 바뀌어서 상수로 어림하면 막대가 잘리고 "+n"이 사라진다.
  let weekH = $state(0);
  let numH = $state(0);
  let laneH = $state(0);
  // 숫자 줄 아래에 들어가는 막대 줄 수. 숫자 줄(0번)은 따로 한 줄 더 있다
  const fit = $derived(laneH ? Math.max(1, Math.floor((weekH - numH) / laneH)) : 1);

  /** 보이는 줄 수(숫자 줄 포함). 넘치면 마지막 한 줄을 "+n" 자리로 비운다.
   *  "+n"은 남는 1fr 행에 놓인다 — 행을 따로 더 잡으면 줄 높이를 넘겨 칸 아래가 잘린다 */
  const lanesFor = (weekBars: { lane: number }[]) => {
    const depth = weekBars.reduce((m, b) => Math.max(m, b.lane + 1), 0);
    return depth <= fit + 1 ? fit + 1 : Math.max(1, fit);
  };
  // repeat(0, …)은 잘못된 CSS라 줄이 하나도 없을 땐 아예 뺀다
  const rows = (lanes: number) =>
    `var(--num-h) ${lanes > 1 ? `repeat(${lanes - 1}, var(--lane-h))` : ''} 1fr`;


  const cells = $derived(monthCells(year, month, weekStart));
  const weeks = $derived(Array.from({ length: 6 }, (_, w) => cells.slice(w * 7, w * 7 + 7)));
  const bars = $derived(weeks.map((days) => layoutWeek(days, items)));
  // 공휴일은 빨간 띠, 띠가 없는 칸(숫자 줄이 넘친 경우 등)에선 숫자를 빨갛게
  const isHoliday = (i: DayItem) => i.calendarId === HOLIDAY_CALENDAR;
  const holidays = $derived(new Set(items.filter(isHoliday).map((i) => ymd(itemDate(i)!))));
  const inMonth = (d: Date) => d.getMonth() === month - 1;

  // 달이 바뀌면 이전 달은 밀려 나가고 새 달이 이어서 들어온다. 다음 달은 아래에서(1), 이전 달은 위에서(-1) 들어온다.
  // 화면을 바꾸기 전에 방향이 정해져 있어야 해서 $effect.pre
  const monthNo = $derived(year * 12 + month);
  let shown = 0;
  let dir = 1;
  $effect.pre(() => {
    dir = monthNo > shown ? 1 : -1;
    shown = monthNo;
  });
  const slide = (side: number) => ({
    y: `${side * dir * 100}%`,
    opacity: 1,
    duration: prefersReducedMotion.current ? 0 : SLIDE_MS
  });
</script>

<div class="grid" class:compact>
  <!-- 크기 재기용. 절대 위치라 격자 칸을 차지하지 않는다 -->
  <span class="probe" style:height="var(--num-h)" bind:clientHeight={numH}></span>
  <span class="probe" style:height="var(--lane-h)" bind:clientHeight={laneH}></span>

  <div class="head">
    {#each weekdays as dow}
      <div class:sun={dow === 0}>{NAMES[dow]}</div>
    {/each}
  </div>

  <!-- 주 줄만 갈아 끼운다. 격자째 바꾸면 위에서 잰 크기가 0부터 다시라 띠가 튄다 -->
  <div class="view">
    {#key monthNo}
      <div class="weeks" in:fly={slide(1)} out:fly={slide(-1)}>
        {#each weeks as days, w}
          {@const lanes = lanesFor(bars[w])}
          {@const hidden = hiddenPerDay(bars[w], lanes)}
          <!-- 날짜 칸은 모든 줄을 덮는 바닥, 막대는 그 위에 칸을 가로질러 얹힌다 -->
          <div
            class="week"
            bind:clientHeight={weekH}
            style:grid-template-rows={rows(lanes)}
          >
            {#each days as date, c (date.getTime())}
              {@const key = ymd(date)}
              <button
                class="cell"
                style:grid-column={c + 1}
                class:other={!inMonth(date)}
                class:today={key === today.key}
                class:sun={date.getDay() === 0 || holidays.has(key)}
                class:onbar={bars[w].some((b) => b.lane === 0 && c >= b.col && c < b.col + b.span)}
                onclick={() => onDayClick?.(date)}
                oncontextmenu={(e) => {
                  if (!onDayMenu) return;
                  e.preventDefault();
                  onDayMenu(date, e);
                }}
              >
                <span class="num">{date.getDate()}</span>
              </button>
            {/each}

            {#each bars[w] as b (b.item.id)}
              {#if b.lane < lanes}
                <!-- 날짜 숫자는 띠 위에 그려져서 숫자를 누르면 그날, 나머지를 누르면 그 일정 -->
                <button
                  class="bar"
                  class:clickable={!!onItemClick}
                  disabled={!onItemClick}
                  onclick={() => onItemClick?.(b.item)}
                  oncontextmenu={(e) => {
                    if (!onDayMenu) return;
                    e.preventDefault();
                    // 여러 칸에 걸친 띠는 마우스가 놓인 칸의 날짜로
                    const r = e.currentTarget.getBoundingClientRect();
                    const k = Math.min(b.span - 1, Math.max(0, Math.floor(((e.clientX - r.left) / r.width) * b.span)));
                    onDayMenu(days[b.col + k], e);
                  }}
                  class:first={b.lane === 0}
                  class:holiday={isHoliday(b.item)}
                  class:done={b.item.done}
                  class:cont-l={b.startsBefore}
                  class:cont-r={b.endsAfter}
                  class:other={!inMonth(days[b.col]) && !inMonth(days[b.col + b.span - 1])}
                  style:grid-column="{b.col + 1} / span {b.span}"
                  style:grid-row={b.lane + 1}
                  style:--c={b.item.color ?? b.item.calendarColor ?? DEFAULT_COLOR}
                  style:--span={b.span}
                  title={b.item.title}
                  ><span class="label"
                    ><span class="title">{b.item.title}</span
                    >{#if b.item.start && !b.item.allDay && !b.startsBefore}<span class="time"
                        >{hhmm(b.item.start)}</span
                      >{/if}</span
                  ></button
                >
              {/if}
            {/each}

            {#each hidden as n, c}
              {#if n > 0}
                <span class="more" style:grid-column={c + 1} style:grid-row={lanes + 1}>+{n}</span>
              {/if}
            {/each}
          </div>
        {/each}
      </div>
    {/key}
  </div>
</div>

<style>
  .grid {
    position: relative;
    display: grid;
    /* 주 6줄의 최소 높이(+사이 선 5px)만 주고 남는 높이를 다 준다 */
    grid-template-rows: auto minmax(calc(var(--cell-min, 5.5rem) * 6 + 5px), 1fr);
    height: 100%;
    /* 글자 크기를 격자 너비에 맞춰 스케일 (아래 cqw) */
    container-type: inline-size;
    box-sizing: border-box;
    gap: 1px;
    background: var(--grid-line, color-mix(in srgb, currentColor 15%, transparent));
    border: 1px solid var(--grid-line, color-mix(in srgb, currentColor 15%, transparent));
    --num-size: clamp(0.66rem, 1.85cqw, 0.95rem);
    --bar-size: clamp(0.55rem, 1.5cqw, 0.75rem);
    /* 숫자 줄은 숫자 높이만큼만 — 넉넉하게 잡으면 그 줄 오른쪽이 통째로 빈다 */
    --lane-h: calc(var(--bar-size) * 1.75 + 1px);
    /* 숫자 줄에도 막대가 앉으니 막대 한 줄보다는 높게 */
    --num-h: max(calc(var(--num-size) * 1.3 + 0.2rem), var(--lane-h));
    /* 숫자 줄 막대가 비켜 앉을 숫자 폭 (칸 여백 + 두 자리 숫자 + 틈) */
    --num-w: calc(0.2rem + var(--num-size) * 1.3 + 0.3rem);
  }
  /* 미끄러지는 동안 두 달이 겹쳐 있다. 밖으로 나간 부분은 자른다 */
  .view {
    display: grid;
    min-height: 0;
    overflow: hidden;
  }
  .weeks {
    grid-area: 1 / 1;
    min-height: 0;
    display: grid;
    /* 칸 높이는 최소값만 주고 남는 높이는 나눠 가짐 — 창 높이가 작으면 알아서 줄어듦 */
    grid-template-rows: repeat(6, minmax(var(--cell-min, 5.5rem), 1fr));
    gap: 1px;
  }
  .compact {
    --cell-min: 1.9rem;
  }
  .probe {
    position: absolute;
    visibility: hidden;
    pointer-events: none;
  }

  .head,
  .week {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    column-gap: 1px;
  }
  /* 주 줄만 줄어들 수 있게. 머리글에 주면 격자가 넘칠 때 머리글 행이 0으로 접혀 첫 주와 겹친다 */
  .week {
    min-height: 0;
    overflow: hidden;
  }

  .head > div {
    background: var(--cell-bg, Canvas);
    padding: 0.35rem 0;
    text-align: center;
    font-size: clamp(0.62rem, 1.7cqw, 0.85rem);
    font-weight: 600;
    opacity: 0.7;
  }

  .cell {
    grid-row: 1 / -1;
    background: var(--cell-bg, Canvas);
    color: inherit;
    border: 0;
    font: inherit;
    text-align: left;
    padding: 0.1rem 0.2rem;
    display: flex;
    align-items: flex-start;
    cursor: pointer;
  }
  .cell:hover,
  .cell:focus-visible {
    /* currentColor면 일요일 칸이 빨갛게 물든다 */
    background: color-mix(in srgb, CanvasText 8%, var(--cell-bg, Canvas));
    outline: none;
  }

  /* 이번 달이 아닌 칸은 바탕을 어둡게 — 칸 전체에 opacity를 주면 격자선이 비쳐서 오히려 밝아져서 섞는다 */
  .cell.other {
    background: color-mix(in srgb, #000 22%, var(--cell-bg, Canvas));
  }
  .cell.other:hover {
    background: color-mix(in srgb, CanvasText 8%, color-mix(in srgb, #000 22%, var(--cell-bg, Canvas)));
  }
  .cell.other .num,
  .bar.other {
    opacity: 0.4;
  }
  .sun {
    color: #d33;
  }

  /* 오늘 동그라미가 한 자리·두 자리 모두 원이 되게 폭 = 줄 높이 */
  .num {
    /* 숫자 줄 띠(z 1)보다 위에. 그래서 숫자를 누르면 그날, 띠 나머지를 누르면 그 일정 */
    position: relative;
    z-index: 2;
    font-size: var(--num-size);
    min-width: 1.3em;
    line-height: 1.3em;
    text-align: center;
    border-radius: 999px;
    font-variant-numeric: tabular-nums;
  }
  /* 띠 색 위에선 빨간 숫자가 묻힌다. 일요일은 머리글이 알려준다 */
  .onbar .num {
    color: CanvasText;
  }
  .today .num {
    background: var(--today, #d33);
    color: var(--on-today, #fff);
    font-weight: 600;
    /* 두 자리면 원에 꽉 낀다. 그림자로 원만 조금 키우고(줄 높이·띠 위치는 그대로) 글자 사이를 좁힌다.
       더 키우면 칸 왼쪽 선택 테두리에 닿는다 */
    box-shadow: 0 0 0 0.07em var(--today, #d33);
    letter-spacing: -0.03em;
  }
  /* 오늘 테두리는 칸 위에 얹는 층으로. 칸에 직접 그리면 나중에 그려지는 띠가 덮는다 */
  .cell {
    position: relative;
  }
  .cell.today::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 2;
    pointer-events: none;
    box-shadow: inset 0 0 0 2px var(--sel, #39f);
  }

  .bar {
    /* 날짜 칸은 선택 테두리 때문에 position이 있어서, 띠도 층을 줘야 칸 위로 올라온다.
       안 그러면 반투명한 칸 배경 아래 깔려 클릭을 칸이 가져간다 */
    position: relative;
    z-index: 1;
    /* 보기 전용이면 클릭은 밑의 날짜 칸이 받는다 */
    pointer-events: none;
    border: 0;
    font-family: inherit;
    text-align: left;
    /* 칸 폭을 꽉 채운다. 위아래 1px만 띄워 줄끼리 붙지 않게 */
    margin: 0 0 1px;
    /* 왼쪽(숫자 앞 여백)과 오른쪽(시각 뒤 여백)이 같아 보이게 */
    --pr: 0.5rem;
    /* 숫자 줄이 아닌 띠도 숫자 폭만큼 비워서 같은 날 띠들의 제목이 한 줄로 서게 */
    --pl: var(--num-w);
    padding: 0 var(--pr) 0 var(--pl);
    /* 줄 높이만으론 글자가 위로 붙는다 — 격자 줄이 늘어나면 막대도 늘어나서. 늘어난 높이 안에서 가운데로 */
    display: flex;
    align-items: center;
    border-radius: 3px;
    font-size: var(--bar-size);
    line-height: calc(var(--lane-h) - 1px);
    white-space: nowrap;
    overflow: hidden;
    background: color-mix(in srgb, var(--c) 45%, transparent);
    color: inherit;
  }
  .bar.clickable {
    pointer-events: auto;
    cursor: pointer;
  }
  .bar.clickable:hover {
    filter: brightness(1.25);
  }
  .bar.clickable:focus-visible {
    outline: 2px solid var(--sel, #39f);
    outline-offset: -2px;
  }
  /* 숫자 줄 띠는 칸 왼쪽 끝부터 깔고 날짜 숫자를 품는다. 글자는 숫자 뒤에서 시작 */
  .bar.first {
    line-height: calc(var(--num-h) - 1px);
  }
  /* [제목 … 시각]. 여러 날 막대는 첫 칸 폭 안에만 — 숫자 줄에선 다음 칸 숫자와 겹치고,
     아래 줄에서도 시각이 막대 맨 끝(며칠 뒤)에 가 있으면 어느 날 시각인지 헷갈린다 */
  .label {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 0.35em;
    max-width: calc((100% + var(--pl) + var(--pr)) / var(--span) - var(--pl) - var(--pr));
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .time {
    flex-shrink: 0;
    opacity: 0.75;
    font-variant-numeric: tabular-nums;
  }
  /* 앞뒤 주로 이어지는 쪽은 끝을 평평하게 붙인다 */
  .bar.cont-l {
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
  }
  .bar.cont-r {
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }
  /* 공휴일은 캘린더 색과 상관없이 빨간 띠. 다른 일정(45%)보다 진하게 칠해 구분한다 */
  .bar.holiday {
    background: color-mix(in srgb, var(--holiday, #e5534b) 75%, transparent);
    color: #fff;
    font-weight: 600;
  }
  .bar.done {
    text-decoration: line-through;
    opacity: 0.5;
  }
  .more {
    pointer-events: none;
    font-size: clamp(0.52rem, 1.35cqw, 0.7rem);
    line-height: var(--lane-h);
    opacity: 0.6;
    padding: 0 0.4rem;
  }
</style>
