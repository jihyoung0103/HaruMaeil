import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { isNewer } from '$lib/version';

type Release = { version: string; url: string };

/** 새 버전 확인 결과. 메인 창이 켤 때·하루마다 확인한다 */
export const update = $state({
  current: '',
  latest: null as Release | null,
  error: '',
  checked: false
});

export const hasUpdate = () => !!update.latest && !!update.current && isNewer(update.latest.version, update.current);

export async function checkUpdate() {
  try {
    update.current ||= await getVersion();
    update.latest = await invoke<Release | null>('latest_release');
    update.error = '';
  } catch (e) {
    // 오프라인 등 — 조용히. 설정 > 정보에서만 보인다
    update.error = String(e);
  } finally {
    update.checked = true;
  }
}
