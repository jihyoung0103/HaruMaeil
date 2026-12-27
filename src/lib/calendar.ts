/** 항목이 속한 캘린더 id. 구글은 'gcal:<캘린더 id>', 'gtask:<목록 id>' */
export const LOCAL_CALENDAR = 'local';
export const HOLIDAY_CALENDAR = 'holiday:kr';
export const DEFAULT_COLOR = '#4a86e8';

export interface DayItem {
  id: string;
  title: string;
  kind: 'event' | 'task';
  start?: Date;
  end?: Date;
  due?: Date;
  done?: boolean;
  /**
   * 시각 없이 날짜만 있는 항목. 구글 일정은 start.dateTime이 없으면 종일, 구글 할 일은 due가
   * 00:00:00Z로 와도 날짜만 유효하므로 항상 종일. 자정 시작 여부로 어림하지 말 것
   */
  allDay: boolean;
  calendarId: string;
  /** 이 항목에만 지정된 색 (구글에서 일정마다 고른 색). 없으면 calendarColor를 쓴다 */
  color?: string;
  /**
   * 조회할 때 calendars 테이블에서 붙는다. color와 따로 두는 이유: 읽은 항목을 다시 저장할 때
   * (로컬 할 일 체크 등) 캘린더 색이 항목 자기 색으로 박혀버리지 않게
   */
  calendarColor?: string;
  /** 조회할 때 붙는 캘린더·할 일 목록 이름 (상세 화면용) */
  calendarName?: string;
  /** 구독·생일처럼 고칠 권한이 없는 캘린더의 항목 */
  readonly?: boolean;
}

export interface Calendar {
  id: string;
  name: string;
  color: string;
  /** 설정에서 끈 캘린더. 처음 받을 때만 이 값으로 넣고, 그 뒤로는 사용자가 고른 값이 DB에 남는다 */
  hidden?: boolean;
  /** 고칠 권한이 없는 캘린더 (구글 accessRole이 owner·writer가 아님) */
  readonly?: boolean;
}

/** 0 = 일요일 시작, 1 = 월요일 시작 */
export type WeekStart = 0 | 1;

/** 로컬 기준 YYYY-MM-DD. toISOString()은 UTC로 밀려서 쓰면 안 됨. */
export const ymd = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/**
 * "2026-09-17"처럼 날짜만 있는 문자열을 new Date()에 그냥 넣으면 UTC 자정으로 읽혀
 * 시간대에 따라 하루 밀린다. 날짜만 있으면 로컬 자정으로 직접 만든다.
 */
export function parseWhen(s: string): Date {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s);
  return m ? new Date(+m[1], +m[2] - 1, +m[3]) : new Date(s);
}

/**
 * month는 1-12. 항상 6주(42칸) 고정 — 달마다 격자 높이가 튀지 않게.
 * Date 생성자가 음수/초과 일자를 알아서 이웃 달로 넘겨줌 (윤년 포함).
 */
export const monthCells = (year: number, month: number, weekStart: WeekStart = 0): Date[] => {
  const lead = (new Date(year, month - 1, 1).getDay() - weekStart + 7) % 7;
  return Array.from({ length: 42 }, (_, i) => new Date(year, month - 1, 1 - lead + i));
};

export const itemDate = (i: DayItem) => i.start ?? i.due;

/** 14:00 */
export const hhmm = (d: Date) => `${d.getHours()}:${String(d.getMinutes()).padStart(2, '0')}`;

const dayStart = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate());
// 반올림: 서머타임이 있는 곳에선 하루가 23·25시간일 수 있다
const dayDiff = (a: Date, b: Date) => Math.round((dayStart(b).getTime() - dayStart(a).getTime()) / 86_400_000);

/**
 * 항목이 차지하는 첫날과 마지막 날(둘 다 자정). 끝 시각은 그 순간을 포함하지 않는다고 본다:
 * 종일 일정의 끝은 다음날 자정으로 오고, 22시~24시 일정이 다음날로 번지면 안 된다.
 */
export function itemDays(i: DayItem): [Date, Date] | null {
  const s = itemDate(i);
  if (!s) return null;
  const first = dayStart(s);
  if (i.kind !== 'event' || !i.end || i.end <= s) return [first, first];
  const last = dayStart(new Date(i.end.getTime() - 1));
  return [first, last];
}

export const coversDay = (i: DayItem, day: Date) => {
  const r = itemDays(i);
  return !!r && r[0] <= dayStart(day) && dayStart(day) <= r[1];
};

export interface Bar {
  item: DayItem;
  /** 0-6, 주 안에서 시작 칸 */
  col: number;
  span: number;
  /** 위에서부터 몇 번째 줄. 0은 날짜 숫자와 같은 줄(숫자가 막대 위에 그려진다) */
  lane: number;
  /** 지난주에서 이어져 옴 / 다음주로 이어짐 — 막대 끝을 평평하게 그린다 */
  startsBefore: boolean;
  endsAfter: boolean;
}

/**
 * 한 주(7칸)에 걸치는 항목을 막대로 배치한다. 한 줄에 겹치지 않게 넣되,
 * 먼저 시작하는 것 → 긴 것 → 할 일 → 이른 시각 순으로 가장 위 빈 줄을 차지한다.
 */
export function layoutWeek(days: Date[], items: DayItem[]): Bar[] {
  const weekFirst = dayStart(days[0]);
  const weekLast = dayStart(days[6]);

  const segs: Omit<Bar, 'lane'>[] = [];
  for (const item of items) {
    const r = itemDays(item);
    if (!r || r[1] < weekFirst || r[0] > weekLast) continue;
    const col = Math.max(0, dayDiff(weekFirst, r[0]));
    const endCol = Math.min(6, dayDiff(weekFirst, r[1]));
    segs.push({
      item,
      col,
      span: endCol - col + 1,
      startsBefore: r[0] < weekFirst,
      endsAfter: r[1] > weekLast
    });
  }

  const rank = (i: DayItem) => (i.kind === 'task' ? 0 : 1);
  const holiday = (i: DayItem) => (i.calendarId === HOLIDAY_CALENDAR ? 0 : 1);
  segs.sort(
    (a, b) =>
      // 공휴일은 먼저 자리를 잡아 그 칸 맨 위에 온다
      holiday(a.item) - holiday(b.item) ||
      a.col - b.col ||
      b.span - a.span ||
      rank(a.item) - rank(b.item) ||
      (a.item.start?.getTime() ?? 0) - (b.item.start?.getTime() ?? 0)
  );

  const used: boolean[][] = []; // used[줄][칸]
  return segs.map((s) => {
    let lane = 0;
    while (used[lane]?.slice(s.col, s.col + s.span).some(Boolean)) lane++;
    used[lane] ??= Array(7).fill(false);
    for (let c = s.col; c < s.col + s.span; c++) used[lane][c] = true;
    return { ...s, lane };
  });
}

/** lanes 줄 안에 못 들어가 안 보이는 막대가 요일 칸마다 몇 개인지 */
export function hiddenPerDay(bars: Bar[], lanes: number): number[] {
  const n = Array(7).fill(0);
  for (const b of bars) if (b.lane >= lanes) for (let c = b.col; c < b.col + b.span; c++) n[c]++;
  return n;
}

/** 사이드 패널이 위에서 아래로 그리는 묶음 */
export interface DayGroups {
  /** 공휴일·기념일 */
  holidays: DayItem[];
  /** 종일 일정 */
  allDay: DayItem[];
  /** 그날 할 일 전부 — 시각 유무와 상관없이 */
  tasks: DayItem[];
  /** 시각 있는 일정 + 시각 있는 할 일, 시작 시각 순 */
  timed: DayItem[];
}

/**
 * 하루치 항목을 묶음별 배열에 나눠 담는다. 한 배열을 정렬로 섞지 않는다 — 정렬하는 건 timed뿐.
 * 시각 있는 할 일은 tasks와 timed 양쪽에 **같은 객체로** 들어간다(의도적 중복). 복사하지 않으므로
 * 한쪽에서 완료 처리하면 양쪽이 같이 바뀐다.
 * 종일 일정의 끝은 다음날 자정이라 coversDay(끝을 포함하지 않음)로 걸러야 하루 밀리지 않는다.
 */
export function dayGroups(items: DayItem[], day: Date): DayGroups {
  const g: DayGroups = { holidays: [], allDay: [], tasks: [], timed: [] };
  for (const i of items) {
    if (!coversDay(i, day)) continue;
    if (i.calendarId === HOLIDAY_CALENDAR) g.holidays.push(i);
    else if (i.kind === 'task') {
      g.tasks.push(i);
      if (!i.allDay) g.timed.push(i);
    } else if (i.allDay) g.allDay.push(i);
    else g.timed.push(i);
  }
  g.timed.sort((a, b) => itemDate(a)!.getTime() - itemDate(b)!.getTime());
  return g;
}

/**
 * 마감에서 오늘까지 며칠 지났나 (날짜 기준, 0 이하면 안 지남). 마감 지난 안 한 할 일은
 * 원래 날짜 칸에 그대로 두고, 오른쪽 목록 "오늘"에 "N일 지남"으로 한 번 더 보인다.
 * 서머타임이 있는 시간대에서도 하루가 23·25시간이라 반올림한다.
 */
export function daysLate(due: Date, today: Date): number {
  const a = new Date(due.getFullYear(), due.getMonth(), due.getDate());
  const b = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  return Math.round((b.getTime() - a.getTime()) / 86_400_000);
}

const DOW = ['일', '월', '화', '수', '목', '금', '토'];
/** 11월 8일 (일) */
export const dayLabel = (d: Date) => `${d.getMonth() + 1}월 ${d.getDate()}일 (${DOW[d.getDay()]})`;

/** 상세 화면 한 줄 시간 — "11월 8일 (일) · 11:00 – 15:00", 여러 날이면 양끝 날짜 */
export function whenText(i: DayItem): string {
  const s = itemDate(i);
  if (!s) return '';
  if (i.kind === 'task') return `${dayLabel(s)}${i.allDay ? '' : ` ${hhmm(s)}`} 마감`;
  const [a, b] = itemDays(i)!;
  const same = a.getTime() === b.getTime();
  if (i.allDay) return same ? `${dayLabel(a)} · 종일` : `${dayLabel(a)} – ${dayLabel(b)} · 종일`;
  if (!i.end) return `${dayLabel(s)} · ${hhmm(s)}`;
  return same
    ? `${dayLabel(s)} · ${hhmm(s)} – ${hhmm(i.end)}`
    : `${dayLabel(s)} ${hhmm(s)} – ${dayLabel(i.end)} ${hhmm(i.end)}`;
}

/**
 * 오른쪽 목록에서 제목 아래 붙는 시간. 여러 날 일정은 시작일에 기간을 한 번에 쓰고
 * ("3월 22일 – 25일 · 4일간"), 진행 중인 날엔 며칠째인지 쓴다 ("3일째 · 25일까지")
 */
export function dayTimeText(i: DayItem, day: Date): string {
  if (i.kind === 'task') return i.allDay ? '할 일' : `${hhmm(i.due!)} 마감`;
  const [a, b] = itemDays(i)!;
  const total = dayDiff(a, b) + 1;
  if (total === 1) return i.allDay ? '종일' : i.end ? `${hhmm(i.start!)} – ${hhmm(i.end)}` : hhmm(i.start!);

  const md = (d: Date) => `${d.getMonth() + 1}월 ${d.getDate()}일`;
  // 같은 달이면 월은 뺀다
  const until = (from: Date) => (b.getMonth() === from.getMonth() ? `${b.getDate()}일` : md(b));
  const nth = dayDiff(a, day) + 1;
  if (nth === 1)
    return i.allDay
      ? `${md(a)} – ${until(a)} · ${total}일간`
      : `${hhmm(i.start!)} – ${md(i.end!)} ${hhmm(i.end!)}`;
  if (nth === total) return i.allDay ? `${total}일째 · 마지막 날` : `~ ${hhmm(i.end!)}`;
  return `${nth}일째 · ${until(day)}까지`;
}

/** 천문연구원 이름은 해마다 표기가 달라서 하나로 맞춘다. 선거는 회차가 붙어 와도 걸리게 통째로 바꾼다 */
const HOLIDAY_RENAME: [RegExp, string][] = [
  [/1월1일/, '신정'],
  [/기독탄신일/, '크리스마스'],
  [/석가탄신일/, '부처님오신날'],
  [/어린이 날/, '어린이날'],
  [/대체휴무일/, '대체공휴일'],
  [/^.*국회의원\s*선거.*$/, '국회의원 선거'],
  [/^.*지방선거.*$/, '지방선거'],
  [/^.*대통령\s*선거.*$/, '대통령 선거']
];

/** 화면에 보일 공휴일 이름. year는 그 해 공휴일 전체 */
export function holidayTitle(h: { date: string; name: string }, year: { date: string; name: string }[]): string {
  // 설날·추석은 전날·당일·다음날이 같은 이름으로 온다. 가운데 날만 당일
  if (/^(설날|추석)$/.test(h.name)) {
    const days = year.filter((x) => x.name === h.name).map((x) => x.date).sort();
    return days[1] === h.date ? h.name : `${h.name} 연휴`;
  }
  return HOLIDAY_RENAME.reduce((name, [from, to]) => name.replace(from, to), h.name);
}
