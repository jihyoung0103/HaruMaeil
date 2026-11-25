<script lang="ts" module>
  export interface MenuItem {
    label: string;
    /** Segoe Fluent Icons 글자 */
    icon?: string;
    danger?: boolean;
    run: () => void;
  }
  export interface MenuState {
    x: number;
    y: number;
    items: MenuItem[];
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';

  /** 우클릭 메뉴. 열 때 부모가 menu에 위치와 항목을 넣고, 닫히면 null로 돌려놓는다 */
  let { menu = $bindable() }: { menu: MenuState | null } = $props();

  let box = $state<HTMLDivElement>();
  let w = $state(0);
  let h = $state(0);
  // 창 오른쪽·아래로 넘치면 안쪽으로 민다
  const left = $derived(menu ? Math.max(4, Math.min(menu.x, innerWidth - w - 4)) : 0);
  const top = $derived(menu ? Math.max(4, Math.min(menu.y, innerHeight - h - 4)) : 0);

  const close = () => (menu = null);

  // 열리면 첫 항목에 포커스 — 키보드(↑↓, Enter)로 바로 고를 수 있게
  $effect(() => {
    if (menu) tick().then(() => box?.querySelector<HTMLButtonElement>('button')?.focus());
  });

  function onKey(e: KeyboardEvent) {
    if (!menu) return;
    if (e.key === 'Escape') return close();
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const items = [...box!.querySelectorAll<HTMLButtonElement>('button')];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    items[(i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus();
  }
</script>

<svelte:window
  onkeydown={onKey}
  onpointerdown={(e) => menu && !box?.contains(e.target as Node) && close()}
  onblur={close}
  onresize={close}
/>
<!-- 스크롤하면 메뉴가 가리키던 칸이 움직이니 닫는다 (안쪽 스크롤도 잡으려고 capture) -->
<svelte:document onscrollcapture={close} />

{#if menu}
  <div class="menu" role="menu" bind:this={box} bind:offsetWidth={w} bind:offsetHeight={h} style:left="{left}px" style:top="{top}px">
    {#each menu.items as it (it.label)}
      <button
        role="menuitem"
        class:danger={it.danger}
        onclick={() => {
          close();
          it.run();
        }}
      >
        <span class="glyph" aria-hidden="true">{it.icon ?? ''}</span>{it.label}
      </button>
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 100;
    min-width: 10rem;
    padding: 4px;
    display: grid;
    gap: 2px;
    background: var(--layer-solid, Canvas);
    border: 1px solid var(--stroke, color-mix(in srgb, CanvasText 12%, transparent));
    border-radius: 8px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.28);
    font-size: 14px;
  }
  button {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    height: 32px;
    padding: 0 0.75rem;
    border: 0;
    border-radius: 4px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }
  button:hover,
  button:focus-visible {
    background: var(--subtle-hover, color-mix(in srgb, CanvasText 8%, transparent));
    outline: none;
  }
  .glyph {
    width: 16px;
    font-family: 'Segoe Fluent Icons', 'Segoe MDL2 Assets', sans-serif;
    font-size: 14px;
  }
  .danger {
    color: var(--danger, #c42b1c);
  }
</style>
