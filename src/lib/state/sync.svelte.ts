import {
  googleStatus,
  googleConnect,
  googleDisconnect,
  syncGoogle,
  type GoogleStatus
} from '$lib/data/google';

// 마지막 동기화 — 앱을 다시 켜도 보이게 저장해둔다
const LAST_SYNC = 'harumaeil.lastSync';
export type LastSync = { at: number; events: number; tasks: number };

function readLast(): LastSync | null {
  try {
    return JSON.parse(localStorage.getItem(LAST_SYNC) ?? 'null');
  } catch {
    return null;
  }
}

export const sync = $state({
  status: { hasClientId: false, connected: false } as GoogleStatus,
  // 도는 동안 띠와 목록 위로 빛이 지나간다 (스켈레톤 로더처럼, 단 내용은 그대로 보인 채로)
  running: false,
  last: readLast(),
  // 저장한 토큰이 죽었다(권한 취소 등). 자동 동기화가 조용히 실패하니 화면 위에 빨갛게 띄운다
  authLost: false
});

// google.rs AUTH_LOST와 같은 문구
const isAuthLost = (e: unknown) => String(e).startsWith('구글 계정 연결이 끊겼습니다');

export const refreshStatus = async () => void (sync.status = await googleStatus());

function record(n: { events: number; tasks: number } | null) {
  sync.last = n && { at: Date.now(), ...n };
  try {
    if (sync.last) localStorage.setItem(LAST_SYNC, JSON.stringify(sync.last));
    else localStorage.removeItem(LAST_SYNC);
  } catch {
    // 저장 못 해도 이번 실행에서는 보인다
  }
}

// 달 단위로 언제 가져왔는지 기억해서, 최근 5분 안에 가져온 달은 건너뛴다 (달을 왔다 갔다 할 때)
const FRESH = 5 * 60_000;
const syncedAt = new Map<string, number>(); // 'YYYY-M' → 가져온 시각
let queue: Promise<unknown> = Promise.resolve();

/** from~to가 걸친 달 중 오래된 것만 가져온다. 한 번에 하나씩 — 겹치면 지우고 넣기가 꼬인다 */
export function syncMonths(from: Date, to: Date, force = false): Promise<void> {
  const job = queue.then(async () => {
    const months: Date[] = [];
    for (let d = new Date(from.getFullYear(), from.getMonth(), 1); d <= to; d = new Date(d.getFullYear(), d.getMonth() + 1, 1))
      months.push(d);
    const key = (d: Date) => `${d.getFullYear()}-${d.getMonth() + 1}`;
    // 앞에서 기다린 동기화가 이미 가져왔을 수 있어서 차례가 왔을 때 본다
    const stale = months.filter((d) => force || !(Date.now() - (syncedAt.get(key(d)) ?? 0) < FRESH));
    if (!stale.length) return;
    const a = stale[0];
    const b = stale[stale.length - 1];
    sync.running = true;
    const t0 = Date.now();
    try {
      record(await syncGoogle(a, new Date(b.getFullYear(), b.getMonth() + 1, 0)));
      sync.authLost = false;
    } catch (e) {
      if (isAuthLost(e)) sync.authLost = true;
      throw e;
    } finally {
      // 금방 끝나면 깜빡이고 말아서 빛이 한 번은 다 지나가게 (애니메이션 1.3초)
      await new Promise((r) => setTimeout(r, Math.max(0, 1300 - (Date.now() - t0))));
      sync.running = false;
    }
    const at = Date.now();
    for (const d of months) if (d >= a && d <= b) syncedAt.set(key(d), at);
  });
  queue = job.catch(() => {});
  return job;
}

// 자동은 실패해도 조용히 — 이전 데이터가 남아 있고 "마지막 동기화 N분 전"이 오래돼 보인다
const autoSync = (from: Date, to: Date) =>
  syncMonths(from, to).catch((e) => console.warn('자동 동기화 실패', e));

/**
 * 메인 창이 초기화 중에 한 번 부른다. range는 지금 보고 있는 구간.
 * 연결 상태를 확인하고, 앱 켤 때·달 이동할 때·켜둔 동안 15분마다 가져온다.
 */
export function useAutoSync(range: () => { from: Date; to: Date }) {
  $effect(() => void refreshStatus());

  // 빠르게 넘기면 멈추고 0.5초 뒤에만
  $effect(() => {
    if (!sync.status.connected) return;
    const { from, to } = range();
    const t = setTimeout(() => autoSync(from, to), 500);
    return () => clearTimeout(t);
  });

  // 폰에서 바꾼 게 위젯에도 오게. 위젯은 이번 달을 보니 그 달도
  $effect(() => {
    if (!sync.status.connected) return;
    const t = setInterval(() => {
      const { from, to } = range();
      autoSync(from, to);
      const n = new Date();
      autoSync(new Date(n.getFullYear(), n.getMonth() - 1, 1), new Date(n.getFullYear(), n.getMonth() + 2, 0));
    }, 15 * 60_000);
    return () => clearInterval(t);
  });
}

// 연결 직후 바로 한 번 가져온다. 안 그러면 연결했는데 화면이 그대로라 실패한 줄 안다
export async function connect(from: Date, to: Date) {
  await googleConnect();
  await syncMonths(from, to, true);
}

export async function disconnect() {
  await googleDisconnect();
  sync.authLost = false;
  syncedAt.clear();
  record(null);
}
