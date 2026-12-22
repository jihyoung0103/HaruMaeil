<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import MonthGrid from '$lib/components/MonthGrid.svelte';
  import DayPanel from '$lib/components/DayPanel.svelte';
  import { monthCells, parseWhen } from '$lib/calendar';
  import { ITEMS_CHANGED } from '$lib/data/db';
  import { itemStore, loadItems } from '$lib/state/items.svelte';
  import { prefs } from '$lib/state/prefs.svelte';
  import { today as todayKey } from '$lib/state/today.svelte';

  // 자정·월말을 넘기면 오늘과 달이 따라 바뀐다 (위젯은 달을 넘기는 버튼이 없다)
  const today = $derived(parseWhen(todayKey.key));
  const year = $derived(today.getFullYear());
  const month = $derived(today.getMonth() + 1);

  // 주 시작 설정은 메인 창에서 바꾸면 storage 이벤트로 여기도 바뀐다
  const cells = $derived(monthCells(year, month, prefs.weekStart));

  async function reload() {
    try {
      await loadItems(cells[0], cells[41]);
    } catch (e) {
      console.error('위젯 조회 실패', e);
    }
  }

  $effect(() => {
    void cells; // 달이 바뀌면 다시 읽는다
    reload();
  });
  $effect(() => {
    const un = listen(ITEMS_CHANGED, reload);
    return () => void un.then((f) => f());
  });
</script>

<!-- 위치 조정 모드에서만 입력이 들어온다. 평소엔 벽지 레이어라 클릭 자체가 안 옴 -->
<div class="widget" data-tauri-drag-region>
  <h1 data-tauri-drag-region>{year}년 {month}월</h1>
  <!-- 격자가 드래그를 먹지 않게. 어차피 위젯은 보기 전용 -->
  <div class="view-only">
    <div class="grid-area">
      <MonthGrid {year} {month} items={itemStore.items} weekStart={prefs.weekStart} compact />
    </div>
    <div class="panel-area"><DayPanel day={today} items={itemStore.items} /></div>
  </div>
</div>

<style>
  :global(html, body) {
    margin: 0;
    background: transparent;
    color-scheme: dark;
  }

  .widget {
    height: 100vh;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr); /* 0 없으면 격자가 min-content 밑으로 안 줄어듦 */
    padding: 0.5rem;
    box-sizing: border-box;
    color: #fff;
    background: rgba(20, 20, 22, 0.45);
    border-radius: 10px;
    /* 바탕화면 이미지 위라 글씨가 묻히지 않게 */
    text-shadow: 0 1px 3px rgba(0, 0, 0, 0.8);
    cursor: move;
    /* 셀 배경을 비워서 아래 반투명 카드가 그대로 비치게 */
    --cell-bg: transparent;
    --grid-line: rgba(255, 255, 255, 0.18);
    --panel-bg: rgba(0, 0, 0, 0.25);
  }

  .view-only {
    pointer-events: none;
    min-height: 0;
    display: flex;
    gap: 0.5rem;
  }
  .grid-area {
    flex: 1;
    min-width: 0;
  }
  .panel-area {
    width: clamp(8rem, 26%, 15rem);
    flex-shrink: 0;
    min-height: 0;
  }

  h1 {
    font-size: 0.9rem;
    margin: 0 0 0.25rem;
    text-align: center;
  }
</style>
