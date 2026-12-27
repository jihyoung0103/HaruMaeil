// node --experimental-strip-types src/lib/calendar.test.ts
import {
  monthCells,
  ymd,
  parseWhen,
  itemDays,
  coversDay,
  layoutWeek,
  hiddenPerDay,
  dayGroups,
  whenText,
  dayTimeText,
  daysLate,
  HOLIDAY_CALENDAR,
  holidayTitle,
  type DayItem
} from './calendar.ts';

const ok = (cond: boolean, msg: string) => {
  if (!cond) throw new Error(msg);
};
const d = (y: number, m: number, day: number, h = 0, min = 0) => new Date(y, m - 1, day, h, min);
const ev = (id: string, start: Date, end?: Date, allDay = false): DayItem => ({
  id,
  title: id,
  kind: 'event',
  start,
  end,
  allDay,
  calendarId: 'c'
});
const task = (id: string, due: Date, allDay: boolean): DayItem => ({ id, title: id, kind: 'task', due, allDay, calendarId: 't' });

// ---- 격자 ----
// 2026-09: 1일이 화요일 → 일요일 시작이면 앞에 일·월 두 칸이 8월
const sep = monthCells(2026, 9);
ok(sep.length === 42, '42칸 고정');
ok(sep[0].getDay() === 0, '첫 칸은 일요일');
ok(ymd(sep[0]) === '2026-08-30', '앞 달 빈칸');
ok(ymd(sep[2]) === '2026-09-01', '1일 위치');

// 월요일 시작
const sepMon = monthCells(2026, 9, 1);
ok(sepMon[0].getDay() === 1, '월요일 시작이면 첫 칸은 월요일');
ok(ymd(sepMon[0]) === '2026-08-31', '월요일 시작 앞 달 빈칸 1칸');
// 2026-11-01은 일요일 → 월요일 시작이면 앞에 6칸
ok(ymd(monthCells(2026, 11, 1)[0]) === '2026-10-26', '1일이 일요일이면 월요일 시작에서 6칸 밀림');
ok(ymd(monthCells(2026, 11, 0)[0]) === '2026-11-01', '1일이 일요일이면 일요일 시작은 빈칸 없음');

// 윤년, 연말/연초
ok(monthCells(2024, 2).some((x) => ymd(x) === '2024-02-29'), '2024는 윤년');
ok(!monthCells(2025, 2).some((x) => ymd(x) === '2025-02-29'), '2025는 평년');
ok(ymd(monthCells(2025, 12)[0]) === '2025-11-30', '12월 시작');
ok(ymd(monthCells(2026, 1)[0]) === '2025-12-28', '1월은 작년으로');

// ---- 날짜 문자열 ----
ok(ymd(parseWhen('2026-09-25')) === '2026-09-25', '날짜만 있는 문자열은 로컬 날짜 그대로');
ok(parseWhen('2026-09-25').getHours() === 0, '로컬 자정');

// ---- 항목이 차지하는 날 ----
const days = (i: DayItem) => itemDays(i)!.map(ymd).join('~');
ok(days(ev('a', d(2026, 9, 17, 11))) === '2026-09-17~2026-09-17', '끝 없는 일정은 하루');
// 구글 종일 일정: 끝이 다음날 자정(배타적)
ok(days(ev('b', d(2026, 9, 30), d(2026, 10, 3))) === '2026-09-30~2026-10-02', '종일 3일짜리');
ok(days(ev('c', d(2026, 9, 17, 22), d(2026, 9, 18, 0))) === '2026-09-17~2026-09-17', '자정에 끝나면 다음날로 안 번짐');
ok(days(ev('e', d(2026, 9, 17, 23), d(2026, 9, 18, 1))) === '2026-09-17~2026-09-18', '밤샘 일정은 이틀');
ok(coversDay(ev('b', d(2026, 9, 30), d(2026, 10, 3)), d(2026, 10, 1)), '가운데 날도 포함');

// ---- 주 단위 막대 배치 ----
// 월요일 시작 주: 2026-09-28(월) ~ 10-04(일)
const week = monthCells(2026, 9, 1).slice(28, 35);
ok(ymd(week[0]) === '2026-09-28' && ymd(week[6]) === '2026-10-04', '테스트용 주 범위');

const bars = layoutWeek(week, [
  ev('capstone', d(2026, 9, 30), d(2026, 10, 3)), // 수~금, 3칸
  ev('lunch', d(2026, 10, 1, 12)), // 목, 캡스톤과 겹침 → 아래 줄
  ev('trip', d(2026, 9, 25), d(2026, 9, 30)), // 지난주부터 화요일까지
  ev('mon', d(2026, 9, 28, 9)), // 월, trip과 겹침
  ev('sun', d(2026, 10, 4, 10), d(2026, 10, 6)), // 일요일에서 다음주로
  ev('other', d(2026, 11, 1)) // 이 주 밖
]);
const by = (id: string) => bars.find((b) => b.item.id === id)!;

ok(bars.length === 5, '주 밖의 항목은 빠짐');
ok(by('capstone').col === 2 && by('capstone').span === 3, '캡스톤: 수요일부터 3칸');
ok(by('trip').col === 0 && by('trip').span === 2 && by('trip').startsBefore, '지난주에서 이어진 막대');
ok(by('sun').col === 6 && by('sun').span === 1 && by('sun').endsAfter, '다음주로 이어지는 막대');
ok(by('trip').lane === 0 && by('mon').lane === 1, '월요일에 겹치면 긴 막대가 위');
ok(by('capstone').lane === 0, '여러 날 막대도 맨 윗줄(숫자 줄)에 앉음');
ok(by('lunch').lane === 1, '캡스톤과 겹치는 목요일 점심은 둘째 줄');
ok(by('sun').lane === 0, '다음주로 이어지는 막대도 맨 윗줄');

const hidden = hiddenPerDay(bars, 1);
ok(hidden.join() === '1,0,0,1,0,0,0', '한 줄만 보일 때 월·목에 하나씩 숨음');

// 공휴일은 그 칸 맨 위 — 앞 칸에서 시작한 긴 막대보다, 먼저 정렬되는 할 일보다도
{
  const chuseok: DayItem = { ...ev('chuseok', d(2026, 10, 1), undefined, true), calendarId: HOLIDAY_CALENDAR };
  const deadline = task('deadline', d(2026, 10, 1), true);
  const b = layoutWeek(week, [ev('capstone', d(2026, 9, 30), d(2026, 10, 3)), deadline, chuseok]);
  const lane = (id: string) => b.find((x) => x.item.id === id)!.lane;
  ok(lane('chuseok') === 0, '공휴일이 맨 위');
  ok(lane('capstone') === 1 && lane('deadline') === 2, '긴 막대와 할 일은 그 아래');
}

// ---- 사이드 패널 묶음 ----
{
  const sep17 = d(2026, 9, 17);
  const holiday: DayItem = { ...ev('holiday', d(2026, 9, 17), undefined, true), calendarId: HOLIDAY_CALENDAR };
  // 구글 종일 일정: 9/17 하루짜리의 end는 9/18 자정
  const allDay17 = ev('allDay17', d(2026, 9, 17), d(2026, 9, 18), true);
  const allDay18 = ev('allDay18', d(2026, 9, 18), d(2026, 9, 19), true);
  // 구글 할 일: 00:00으로 와도 날짜만 유효
  const dateTask = task('dateTask', d(2026, 9, 17), true);
  const timedTask = task('timedTask', d(2026, 9, 17, 14), false);
  const late = ev('late', d(2026, 9, 17, 19), d(2026, 9, 17, 20));
  const early = ev('early', d(2026, 9, 17, 9), d(2026, 9, 17, 10));
  // 자정에 시작하지만 시각이 있는 일정 — 종일로 오판하면 안 됨
  const midnight = ev('midnight', d(2026, 9, 17, 0), d(2026, 9, 17, 1));
  const overnight = ev('overnight', d(2026, 9, 16, 23), d(2026, 9, 17, 1));

  const items = [late, dateTask, allDay18, holiday, timedTask, early, allDay17, midnight, overnight];
  const g = dayGroups(items, sep17);
  const ids = (xs: DayItem[]) => xs.map((x) => x.id).join();

  ok(ids(g.holidays) === 'holiday', '공휴일 묶음');
  ok(ids(g.allDay) === 'allDay17', '종일: 끝이 다음날 자정이어도 하루만, 다음날 일정은 안 들어옴');
  ok(ids(g.tasks) === 'dateTask,timedTask', '할 일은 시각 유무 상관없이 전부');
  ok(ids(g.timed) === 'overnight,midnight,early,timedTask,late', '시각 있는 것만 시작 시각 순');
  ok(g.timed.includes(timedTask) && g.tasks.includes(timedTask), '시각 있는 할 일은 양쪽에 같은 객체');
  ok(!g.timed.includes(dateTask), '00:00 할 일을 시각 있음으로 오판하지 않음');

  const g18 = dayGroups(items, d(2026, 9, 18));
  ok(ids(g18.allDay) === 'allDay18', '다음날에는 전날 종일 일정이 번지지 않음');
  ok(g18.timed.length === 0 && g18.tasks.length === 0, '다음날 나머지 비어 있음');
}

// ---- 상세·목록 시간 글자 ----
{
  ok(whenText(ev('a', d(2026, 11, 8, 11), d(2026, 11, 8, 15))) === '11월 8일 (일) · 11:00 – 15:00', '하루 일정');
  ok(whenText(ev('b', d(2026, 11, 8), d(2026, 11, 9), true)) === '11월 8일 (일) · 종일', '종일 하루 (끝은 다음날 자정)');
  ok(whenText(ev('c', d(2026, 11, 8), d(2026, 11, 11), true)) === '11월 8일 (일) – 11월 10일 (화) · 종일', '종일 여러 날');
  ok(whenText(ev('e', d(2026, 11, 8, 23), d(2026, 11, 9, 1))) === '11월 8일 (일) 23:00 – 11월 9일 (월) 1:00', '밤샘');
  ok(whenText(ev('f', d(2026, 11, 8, 22), d(2026, 11, 9, 0))) === '11월 8일 (일) · 22:00 – 0:00', '자정에 끝나면 하루');
  ok(whenText(task('t', d(2026, 11, 8), true)) === '11월 8일 (일) 마감', '할 일');
  const night = ev('n', d(2026, 11, 8, 23), d(2026, 11, 10, 1));
  ok(dayTimeText(night, d(2026, 11, 8)) === '23:00 – 11월 10일 1:00', '여러 날: 첫날');
  ok(dayTimeText(night, d(2026, 11, 9)) === '2일째 · 10일까지', '여러 날: 가운데');
  ok(dayTimeText(night, d(2026, 11, 10)) === '~ 1:00', '여러 날: 마지막 날');
  ok(dayTimeText(ev('a', d(2026, 11, 8, 11), d(2026, 11, 8, 15)), d(2026, 11, 8)) === '11:00 – 15:00', '하루');
  // 종일의 끝은 다음날 자정으로 온다
  const exam = ev('x', d(2027, 3, 22), d(2027, 3, 26), true);
  ok(dayTimeText(exam, d(2027, 3, 22)) === '3월 22일 – 25일 · 4일간', '종일 여러 날: 시작일');
  ok(dayTimeText(exam, d(2027, 3, 24)) === '3일째 · 25일까지', '종일 여러 날: 진행 중');
  ok(dayTimeText(exam, d(2027, 3, 25)) === '4일째 · 마지막 날', '종일 여러 날: 마지막 날');
  const cross = ev('y', d(2027, 3, 30), d(2027, 4, 3), true);
  ok(dayTimeText(cross, d(2027, 3, 30)) === '3월 30일 – 4월 2일 · 4일간', '달을 넘김');
  ok(dayTimeText(cross, d(2027, 3, 31)) === '2일째 · 4월 2일까지', '달을 넘김: 진행 중');
  ok(dayTimeText(ev('z', d(2026, 11, 8), d(2026, 11, 9), true), d(2026, 11, 8)) === '종일', '종일 하루');
}

console.log('ok');

// 밀린 할 일 — 날짜만 본다 (마감 시각·오늘 시각은 상관없음)
ok(daysLate(d(2026, 11, 28), d(2026, 11, 30, 15)) === 2, '이틀 지남');
ok(daysLate(d(2026, 11, 30, 23), d(2026, 11, 30, 1)) === 0, '오늘 마감은 안 지남');
ok(daysLate(d(2026, 10, 31), d(2026, 11, 1)) === 1, '달 넘어가도 하루');
ok(daysLate(d(2026, 12, 1), d(2026, 11, 30)) === -1, '앞으로 마감은 음수');
console.log('daysLate ok');

// 공휴일 이름 — 해마다 다른 표기를 하나로, 명절은 가운데 날만 당일
{
  const one = (name: string) => holidayTitle({ date: '2026-01-01', name }, []);
  const cases: [string, string][] = [
    ['1월1일', '신정'],
    ['신정', '신정'],
    ['대체공휴일(기독탄신일)', '대체공휴일(크리스마스)'],
    ['석가탄신일', '부처님오신날'],
    ['어린이 날', '어린이날'],
    ['대체휴무일', '대체공휴일'],
    ['대체공휴일(설날)', '대체공휴일(설날)'],
    ['국회의원선거일', '국회의원 선거'],
    ['제21대 국회의원선거', '국회의원 선거'],
    ['전국동시지방선거', '지방선거'],
    ['대통령선거일', '대통령 선거'],
    ['임시공휴일(제21대 대통령 선거)', '대통령 선거'],
    ['임시공휴일', '임시공휴일'],
    ['개천절', '개천절']
  ];
  for (const [from, to] of cases) ok(one(from) === to, `${from} → ${one(from)}`);

  // 2017년 추석: 첫날이 개천절과 겹친다
  const y2017 = [
    { date: '2017-10-03', name: '개천절' },
    ...['2017-10-03', '2017-10-04', '2017-10-05'].map((date) => ({ date, name: '추석' }))
  ];
  ok(y2017.map((h) => holidayTitle(h, y2017)).join() === '개천절,추석 연휴,추석,추석 연휴', '명절 가운데 날');
}
console.log('holidayTitle ok');
