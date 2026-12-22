<script lang="ts" module>
  /** 폼 칸 그대로의 값. 날짜는 YYYY-MM-DD, 시각은 HH:MM */
  export interface Fields {
    title: string;
    allDay: boolean;
    sd: string;
    st: string;
    ed: string;
    et: string;
    location: string;
    description: string;
    /** '' = 안 함. 구글 RRULE FREQ 값 */
    repeat?: string;
  }
  /** 저장할 때 넘기는 값. 종일 일정의 end는 마지막 날 다음날 자정(끝 제외) — 구글과 같은 방식 */
  export interface FormValue {
    title: string;
    start: Date;
    end?: Date;
    allDay: boolean;
    location: string;
    description: string;
    repeat: string;
  }
</script>

<script lang="ts">
  /** 일정·할 일 입력 폼. 상세의 "수정"과 날짜 우클릭의 "추가"가 같이 쓴다 */
  let {
    kind,
    init,
    extra,
    repeatable = false,
    note = '',
    submitLabel = '저장',
    onSubmit,
    onCancel
  }: {
    kind: 'event' | 'task';
    init: Fields;
    /** 장소·설명 칸을 보일지 (구글 항목만 — 로컬 DB엔 칸이 없다) */
    extra: boolean;
    /** 반복 선택칸 — 새 구글 일정만 (반복은 구글이 펼쳐 준다. 로컬 일정·할 일은 안 됨) */
    repeatable?: boolean;
    note?: string;
    submitLabel?: string;
    onSubmit: (v: FormValue) => Promise<void>;
    onCancel: () => void;
  } = $props();

  // 처음 값만 복사해서 쓴다 — 부모가 init을 다시 만들어도 입력 중인 값이 날아가지 않게
  // svelte-ignore state_referenced_locally
  let f = $state({ ...init });
  let saving = $state(false);
  let error = $state('');

  const at = (date: string, time = '00:00') => {
    const [y, mo, d] = date.split('-').map(Number);
    const [h, mi] = time.split(':').map(Number);
    return new Date(y, mo - 1, d, h, mi);
  };

  async function save() {
    if (saving) return; // 구글 왕복 중에 Enter를 또 눌러 두 번 만들지 않게
    if (!f.title.trim()) return void (error = '제목을 입력하세요.');
    if (!f.sd || (kind === 'event' && !f.ed)) return void (error = '날짜를 입력하세요.');
    const start = kind === 'event' && !f.allDay ? at(f.sd, f.st) : at(f.sd);
    let end: Date | undefined;
    if (kind === 'event') {
      const ed = at(f.ed);
      end = f.allDay ? new Date(ed.getFullYear(), ed.getMonth(), ed.getDate() + 1) : at(f.ed, f.et);
      if (end <= start) return void (error = '끝이 시작보다 뒤여야 합니다.');
    }
    saving = true;
    error = '';
    try {
      await onSubmit({
        title: f.title.trim(),
        start,
        end,
        allDay: kind === 'task' || f.allDay,
        location: f.location,
        description: f.description,
        repeat: f.repeat ?? ''
      });
    } catch (e) {
      error = String(e); // 실패하면 입력은 남겨둔다 — 다시 누르면 된다
    } finally {
      saving = false;
    }
  }

  // 시작 날짜를 끝 날짜 뒤로 옮기면 끝도 따라간다 (여러 날 일정 만들 때 끝을 매번 고치지 않게)
  function moveStart() {
    if (f.ed && f.sd > f.ed) f.ed = f.sd;
  }
</script>

<form
  onsubmit={(e) => {
    e.preventDefault();
    save();
  }}
>
  <!-- svelte-ignore a11y_autofocus -->
  <label class="full">제목 <input bind:value={f.title} autofocus /></label>
  {#if kind === 'event'}
    <label class="check"><input type="checkbox" bind:checked={f.allDay} /> 종일</label>
    <div class="pair">
      <label>시작 <input type="date" bind:value={f.sd} onchange={moveStart} /></label>
      {#if !f.allDay}<label>&nbsp;<input type="time" bind:value={f.st} /></label>{/if}
    </div>
    <div class="pair">
      <label>끝 <input type="date" bind:value={f.ed} /></label>
      {#if !f.allDay}<label>&nbsp;<input type="time" bind:value={f.et} /></label>{/if}
    </div>
  {:else}
    <label class="full">날짜 <input type="date" bind:value={f.sd} /></label>
  {/if}
  {#if repeatable && kind === 'event'}
    <label class="full"
      >반복
      <select bind:value={f.repeat}>
        <option value="">안 함</option>
        <option value="DAILY">매일</option>
        <option value="WEEKLY">매주</option>
        <option value="MONTHLY">매월</option>
        <option value="YEARLY">매년</option>
      </select>
    </label>
  {/if}
  {#if extra}
    {#if kind === 'event'}
      <label class="full">장소 <input bind:value={f.location} /></label>
    {/if}
    <label class="full"
      >{kind === 'task' ? '메모' : '설명'} <textarea rows="4" bind:value={f.description}></textarea></label
    >
  {/if}
  {#if note}<p class="hint">{note}</p>{/if}
  {#if error}<p class="err">{error}</p>{/if}
  <div class="actions">
    <button type="button" onclick={onCancel} disabled={saving}>취소</button>
    <button type="submit" class="primary" disabled={saving}>{saving ? '저장 중…' : submitLabel}</button>
  </div>
</form>

<style>
  form {
    display: grid;
    gap: 0.75rem;
  }
  form label {
    display: grid;
    gap: 0.25rem;
    font-size: 12px;
    color: var(--text-2);
  }
  button,
  input,
  select,
  textarea {
    font: inherit;
    color: inherit;
    box-sizing: border-box;
    border-radius: 4px;
  }
  button {
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--stroke);
    background: var(--control);
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: var(--control-hover);
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .primary {
    background: var(--accent);
    border-color: transparent;
    color: var(--on-accent);
    font-weight: 600;
  }
  .primary:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent) 88%, CanvasText);
  }
  form input:not([type='checkbox']),
  select,
  textarea {
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--stroke);
    border-bottom-color: var(--stroke-strong);
    background: var(--control);
    font-size: 14px;
    color: CanvasText;
  }
  textarea {
    height: auto;
    padding: 6px 10px;
    resize: vertical;
  }
  /* 펼친 목록은 배경을 따로 안 주면 흰 바탕이라 흰 글자가 안 보인다 */
  option {
    background: var(--layer-solid);
  }
  form input:focus,
  select:focus,
  textarea:focus {
    outline: none;
    border-bottom: 2px solid var(--accent);
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.5rem;
  }
  label.check {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 14px;
    color: inherit;
  }
  .check input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
    margin: 0;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 0.25rem;
  }
  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--text-2);
  }
  .err {
    margin: 0;
    font-size: 12px;
    color: var(--danger);
  }
</style>
