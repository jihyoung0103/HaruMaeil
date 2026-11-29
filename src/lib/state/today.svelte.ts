import { ymd } from '$lib/calendar';

/**
 * 오늘 날짜(YYYY-MM-DD). 1분마다 확인해서 자정을 넘기면 바뀐다 — 창을 며칠씩 켜 두니까.
 * 창마다(메인·위젯) 따로 돈다.
 */
export const today = $state({ key: ymd(new Date()) });
setInterval(() => {
  const k = ymd(new Date());
  if (k !== today.key) today.key = k;
}, 60_000);
