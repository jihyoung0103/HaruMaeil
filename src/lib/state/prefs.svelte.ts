import { listen } from '@tauri-apps/api/event';
import type { WeekStart } from '$lib/calendar';
import { getSetting, setSetting, SETTING_CHANGED } from '$lib/data/db';

/**
 * 화면 설정. DB에 두고, 바꾸면 SETTING_CHANGED로 다른 창(위젯)도 따라 바꾼다.
 * DB를 읽기 전 잠깐은 기본값(일요일 시작)으로 그린다.
 */
const WEEK_START = 'weekStart';
const OLD_KEY = 'harumaeil.weekStart'; // 예전엔 localStorage에 있었다

export const prefs = $state({ weekStart: 0 as WeekStart });

const parse = (v: string | null): WeekStart => (v === '1' ? 1 : 0);

async function load() {
  let v = await getSetting(WEEK_START);
  if (v === null) {
    // 처음 한 번: 예전 저장값을 옮긴다
    try {
      v = localStorage.getItem(OLD_KEY);
    } catch {
      v = null;
    }
    if (v !== null) await setSetting(WEEK_START, v);
  }
  prefs.weekStart = parse(v);
}
load().catch((e) => console.warn('설정을 못 읽음', e));

export async function setWeekStart(v: WeekStart) {
  const before = prefs.weekStart;
  prefs.weekStart = v;
  try {
    await setSetting(WEEK_START, String(v));
  } catch (e) {
    prefs.weekStart = before;
    console.warn('설정 저장 실패', e);
  }
}

listen<{ key: string; value: string | null }>(SETTING_CHANGED, (e) => {
  if (e.payload.key === WEEK_START) prefs.weekStart = parse(e.payload.value);
});
