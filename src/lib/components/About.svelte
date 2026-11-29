<script lang="ts">
  import { getVersion } from '@tauri-apps/api/app';
  import icon from '../../../src-tauri/icons/128x128.png';
  // Pretendard(OFL 1.1)는 라이선스 전문을 같이 배포해야 한다 — 빌드에 그대로 넣어 앱 안에서 보여준다
  import ofl from 'pretendard/dist/LICENSE.txt?raw';

  const HOME = 'https://jihyoung0103.github.io/HaruMaeil/';
  const REPO = 'https://github.com/jihyoung0103/HaruMaeil';

  // 빌드에 든 버전(tauri.conf.json)을 읽는다 — 버전을 올리면 따라 바뀐다
  let version = $state('');
  $effect(() => void getVersion().then((v) => (version = v)));
</script>

<!-- target=_blank 링크는 opener 플러그인이 기본 브라우저로 연다 -->
<div class="app">
  <img src={icon} alt="" width="48" height="48" />
  <div>
    <div class="name">하루매일 <span class="en">HaruMaeil</span></div>
    <div class="ver">버전 {version}</div>
  </div>
</div>

<dl>
  <dt>제작</dt>
  <dd class="who">
    조지형
    <a class="gh" href="https://github.com/jihyoung0103" target="_blank" rel="noreferrer">
      <!-- GitHub 마크 (Octicons, MIT) -->
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"
        ><path
          fill="currentColor"
          d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"
        /></svg
      >jihyoung0103</a
    >
  </dd>

  <dt>링크</dt>
  <dd class="links">
    <a href={HOME} target="_blank" rel="noreferrer">홈페이지</a>
    <a href={`${HOME}privacy.html`} target="_blank" rel="noreferrer">개인정보처리방침</a>
    <a href={REPO} target="_blank" rel="noreferrer">GitHub</a>
    <a href={`${REPO}/issues`} target="_blank" rel="noreferrer">문제 신고</a>
  </dd>

  <dt>데이터</dt>
  <dd>
    공휴일: 한국천문연구원 특일정보 (<a href="https://www.data.go.kr/" target="_blank" rel="noreferrer"
      >공공데이터포털</a
    >)
  </dd>

  <dt>오픈소스</dt>
  <dd>
    <ul>
      <li>
        <a href="https://github.com/orioncactus/pretendard" target="_blank" rel="noreferrer">Pretendard</a> — SIL
        Open Font License 1.1
        <details>
          <summary>라이선스 전문</summary>
          <pre>{ofl}</pre>
        </details>
      </li>
      <li>
        <a href="https://tauri.app/" target="_blank" rel="noreferrer">Tauri</a> — MIT / Apache-2.0
      </li>
      <li>
        <a href="https://svelte.dev/" target="_blank" rel="noreferrer">Svelte</a> — MIT
      </li>
      <li>
        그 밖의 라이브러리는
        <a href={`${REPO}/blob/main/package.json`} target="_blank" rel="noreferrer">package.json</a>·<a
          href={`${REPO}/blob/main/src-tauri/Cargo.toml`}
          target="_blank"
          rel="noreferrer">Cargo.toml</a
        > 참고
      </li>
    </ul>
  </dd>
</dl>

<p class="copy">© 2026 조지형 · MIT 라이선스</p>

<style>
  .app {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    margin-bottom: 0.75rem;
  }
  .name {
    font-size: 1rem;
    font-weight: 700;
  }
  .en {
    font-weight: 400;
    font-size: 0.85rem;
    color: var(--text-2);
  }
  .ver {
    font-size: 0.8rem;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }

  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.45rem 1rem;
    margin: 0;
    font-size: 13px;
  }
  dt {
    color: var(--text-2);
  }
  dd {
    margin: 0;
    min-width: 0;
  }
  a {
    color: var(--accent);
    text-decoration: none;
  }
  a:hover {
    text-decoration: underline;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }
  .gh {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.75rem;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 0.25rem;
  }
  summary {
    cursor: pointer;
    color: var(--text-2);
    font-size: 12px;
  }
  pre {
    max-height: 12rem;
    overflow: auto;
    margin: 0.35rem 0 0;
    padding: 0.5rem;
    font-size: 11px;
    white-space: pre-wrap;
    background: var(--control);
    border: 1px solid var(--stroke);
    border-radius: 4px;
  }
  .copy {
    margin: 0.75rem 0 0;
    font-size: 12px;
    color: var(--text-2);
  }
</style>
