import { invoke } from '@tauri-apps/api/core';
import { ymd, parseWhen, DEFAULT_COLOR, type Calendar, type DayItem } from '$lib/calendar';
import { dropGoogleKrHolidays, replaceCalendars, replaceOverdue, saveRemote, saveItem } from './db';

export interface GoogleStatus {
  hasClientId: boolean;
  connected: boolean;
}

interface RemoteCalendar {
  id: string;
  name: string;
  /** 할 일 목록은 구글이 색을 안 준다 */
  color: string | null;
  /** 처음 받을 때 꺼둘지 (구글에서 체크를 꺼 둔 캘린더, 다른 나라 공휴일 구독 캘린더) */
  hidden: boolean;
  /** 고칠 권한이 없는 캘린더 (구독·생일) */
  readonly: boolean;
}

interface RemoteEvent {
  id: string;
  /** 소속 캘린더 id */
  calendar: string;
  title: string;
  start: string;
  end: string | null;
  allDay: boolean;
  /** 일정에 따로 고른 색 */
  color: string | null;
}

interface RemoteTask {
  id: string;
  list: string;
  title: string;
  /** YYYY-MM-DD */
  due: string;
  done: boolean;
}

export const googleStatus = () => invoke<GoogleStatus>('google_status');
export const googleConnect = () => invoke<void>('google_connect');
export const googleDisconnect = () => invoke<void>('google_disconnect');

/** 구글이 색을 안 주는 할 일 목록용. id로 골라서 목록마다 색이 항상 같게 */
const TASK_COLORS = ['#8e24aa', '#e67c73', '#f6bf26', '#039be5', '#f4511e', '#7986cb', '#616161'];
const colorFor = (id: string) =>
  TASK_COLORS[[...id].reduce((h, ch) => (h * 31 + ch.charCodeAt(0)) >>> 0, 0) % TASK_COLORS.length];

type RemoteEvents = { calendars: RemoteCalendar[]; events: RemoteEvent[] };
type RemoteTasks = { lists: RemoteCalendar[]; tasks: RemoteTask[] };
type Local = { calendars: Calendar[]; items: DayItem[] };

const eventsToLocal = (r: RemoteEvents): Local => ({
  calendars: r.calendars.map((c) => ({ ...c, color: c.color ?? DEFAULT_COLOR })),
  items: r.events.map((e) => ({
    id: e.id,
    title: e.title,
    kind: 'event',
    start: parseWhen(e.start),
    end: e.end ? parseWhen(e.end) : undefined,
    // start.dateTime 없이 start.date만 온 일정
    allDay: e.allDay,
    calendarId: e.calendar,
    color: e.color ?? undefined
  }))
});

const tasksToLocal = (r: RemoteTasks): Local => ({
  calendars: r.lists.map((l) => ({ ...l, color: l.color ?? colorFor(l.id) })),
  items: r.tasks.map((t) => ({
    id: t.id,
    title: t.title,
    kind: 'task',
    due: parseWhen(t.due),
    done: t.done,
    // 구글 할 일 due는 00:00:00Z로 와도 날짜만 유효하다 — 시각 있음으로 보지 않는다
    allDay: true,
    calendarId: t.list
  }))
});

/** 구글 캘린더 일정과 할 일을 구간만큼 받아 SQLite의 해당 캘린더들을 갈아끼운다 */
export async function syncGoogle(from: Date, to: Date): Promise<{ events: number; tasks: number }> {
  const end = new Date(to.getFullYear(), to.getMonth(), to.getDate() + 1);

  const [cal, tasks] = await Promise.all([
    invoke<RemoteEvents>('google_events', {
      timeMin: from.toISOString(),
      timeMax: end.toISOString()
    }),
    // 할 일 마감은 날짜만 의미가 있고 구글은 그걸 UTC 자정으로 저장한다.
    // 로컬 자정을 ISO로 바꿔 넘기면 UTC보다 느린 시간대에서 첫날이 빠지므로 날짜로 경계를 만든다
    invoke<RemoteTasks>('google_tasks', {
      dueMin: `${ymd(from)}T00:00:00.000Z`,
      dueMax: `${ymd(end)}T00:00:00.000Z`
    })
  ]);

  const e = eventsToLocal(cal);
  const t = tasksToLocal(tasks);
  await dropGoogleKrHolidays(); // 화면은 바로 아래에서 다시 읽는다
  await replaceCalendars([...e.calendars, ...t.calendars], from, to, [...e.items, ...t.items]);

  // 밀린 할 일은 구간과 상관없이 — 몇 달 전 마감도 "오늘"에 보이게
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const late = tasksToLocal(
    await invoke<RemoteTasks>('google_overdue_tasks', { dueMax: `${ymd(today)}T00:00:00.000Z` })
  );
  await replaceOverdue(late.calendars, late.items, today);
  return { events: cal.events.length, tasks: tasks.tasks.length };
}

/** 로컬 캘린더·공휴일이 아닌, 구글에서 온 항목 */
export const isGoogle = (i: DayItem) =>
  i.calendarId.startsWith('gcal:') || i.calendarId.startsWith('gtask:');

/**
 * 일정은 기본 캘린더에, 할 일은 기본 할 일 목록에 만들고, 구글이 돌려준 것을 로컬에 넣는다.
 * 구글이 준 id로 저장해야 다음 동기화가 같은 항목으로 알아보고 겹치지 않는다.
 */
export async function addToGoogle(kind: 'event' | 'task', e: ItemEdit): Promise<void> {
  const t = (d: Date) => (e.allDay ? ymd(d) : d.toISOString());
  const local =
    kind === 'task'
      ? tasksToLocal(
          await invoke<RemoteTasks>('google_add_task', { title: e.title, due: ymd(e.start), notes: e.description })
        )
      : eventsToLocal(
          await invoke<RemoteEvents>('google_add_event', {
            title: e.title,
            allDay: e.allDay,
            start: t(e.start),
            // 구글은 끝이 필수다. 종일이면 마지막 날 다음날(끝 제외)
            end: t(e.end!),
            location: e.location,
            description: e.description,
            recurrence: e.repeat ? [`RRULE:FREQ=${e.repeat}`] : null,
            timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
          })
        );
  await saveRemote(local.calendars, local.items);
}

export const googleDelete = (id: string) => invoke<void>('google_delete', { id });
export const googleSetDone = (id: string, done: boolean) =>
  invoke<void>('google_set_done', { id, done });

/** 구글이 주는 항목 원본 (상세 화면에서 장소·설명·참석자 등을 꺼낸다) */
export const googleGet = (id: string) => invoke<Record<string, any>>('google_get', { id });

export interface ItemEdit {
  title: string;
  /** 할 일은 날짜만 쓴다 */
  start: Date;
  /** 일정만. 종일이면 마지막 날 다음날 자정(끝 제외), 아니면 끝 시각 */
  end?: Date;
  allDay: boolean;
  /** 바꾼 경우에만 넣는다 — 안 바꾼 설명을 다시 보내면 구글 쪽 서식(링크 등)이 날아간다 */
  location?: string;
  description?: string;
  /** 새로 만들 때만. 구글 RRULE FREQ 값 (DAILY·WEEKLY·MONTHLY·YEARLY) */
  repeat?: string;
}

/** 고친 내용을 구글에 먼저 보내고(실패하면 로컬도 그대로), 성공하면 로컬에 반영 */
export async function updateItem(item: DayItem, e: ItemEdit): Promise<void> {
  const day = new Date(e.start.getFullYear(), e.start.getMonth(), e.start.getDate());
  if (isGoogle(item)) {
    let body: Record<string, unknown>;
    if (item.kind === 'task') {
      body = { title: e.title, due: `${ymd(day)}T00:00:00.000Z` };
      if (e.description !== undefined) body.notes = e.description;
    } else {
      // 종일↔시각 전환 때 반대쪽 필드를 null로 지우지 않으면 구글이 둘 다 있다고 거절한다
      const t = (d: Date) => (e.allDay ? { date: ymd(d), dateTime: null } : { dateTime: d.toISOString(), date: null });
      body = { summary: e.title, start: t(e.start), end: t(e.end!) };
      if (e.location !== undefined) body.location = e.location;
      if (e.description !== undefined) body.description = e.description;
    }
    await invoke('google_patch', { id: item.id, body });
  }
  await saveItem(
    item.kind === 'task'
      ? { ...item, title: e.title, due: day, allDay: true }
      : { ...item, title: e.title, start: e.allDay ? day : e.start, end: e.end, allDay: e.allDay }
  );
}
