import { invoke } from '@tauri-apps/api/core';
import { HOLIDAY_CALENDAR, holidayTitle, parseWhen, type Calendar, type DayItem } from '$lib/calendar';
import { replaceCalendars } from './db';

const CALENDAR: Calendar = { id: HOLIDAY_CALENDAR, name: '공휴일', color: '#0b8043' };

/** 쉬는 날이 아닌 기념일. 공휴일 캘린더에 넣으면 빨간 날이 되므로 따로 둔다 */
const ANNIVERSARY: Calendar = { id: 'anniversary', name: '기념일', color: '#e0559b', readonly: true };
/** 해마다 날짜가 같은 날만 (월-일, 이름) */
const ANNIVERSARIES: [string, string][] = [
  ['02-14', '밸런타인데이'],
  ['03-14', '화이트데이'],
  ['05-08', '어버이날'],
  ['05-15', '스승의날'],
  ['10-31', '핼러윈'],
  ['11-11', '빼빼로데이'],
  ['12-24', '크리스마스 이브']
];

/** 이번 실행에서 이미 받은 해. 임시공휴일이 나중에 지정돼도 앱을 다시 켜면 반영된다 */
const fetched = new Set<number>();

/**
 * 격자에 보이는 해들의 기념일과 공휴일을 DB에 넣는다. 공휴일은 실행당 해마다 한 번만 묻고,
 * 실패하면 이전에 받아둔 것이 그대로 남는다.
 */
export async function ensureHolidays(from: Date, to: Date): Promise<void> {
  for (const year of new Set([from.getFullYear(), to.getFullYear()])) {
    if (fetched.has(year)) continue;
    fetched.add(year); // 실패해도 같은 실행에서 계속 다시 묻지 않게 먼저 표시
    const jan1 = new Date(year, 0, 1);
    const dec31 = new Date(year, 11, 31);

    // 공휴일보다 먼저 — 인터넷이 안 돼도 뜨게
    await replaceCalendars(
      [ANNIVERSARY],
      jan1,
      dec31,
      ANNIVERSARIES.map(([md, title]) => ({
        id: `${ANNIVERSARY.id}:${year}-${md}:${title}`,
        title,
        kind: 'event',
        start: parseWhen(`${year}-${md}`),
        allDay: true,
        calendarId: ANNIVERSARY.id
      }))
    );

    const rows = await invoke<{ date: string; name: string }[]>('holidays', { year });
    const items: DayItem[] = rows.map((r) => ({
      // 같은 날 공휴일이 둘일 수 있다 (예: 어린이날과 부처님오신날이 겹친 2025-05-05)
      id: `${HOLIDAY_CALENDAR}:${r.date}:${r.name}`,
      title: holidayTitle(r, rows),
      kind: 'event',
      start: parseWhen(r.date),
      allDay: true,
      calendarId: HOLIDAY_CALENDAR
    }));
    await replaceCalendars([CALENDAR], jan1, dec31, items);
  }
}
