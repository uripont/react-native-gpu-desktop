import { globSync, readFileSync, writeFileSync } from 'node:fs';

const { GITHUB_SHA: sha, GITHUB_RUN_ID: run, GITHUB_REPOSITORY: repo, PAGES_BASE_URL: base } = process.env;
const github = `https://github.com/${repo}`;

// Expo prefixes asset imports and the favicon, but leaves absolute CSS URLs alone.
for (const file of globSync('dist/_expo/static/css/*.css')) {
  writeFileSync(file, readFileSync(file, 'utf8').replaceAll('/fonts/', `${base}/fonts/`));
}

const styles = `<style>
  html { background: #edf2ee; }
  body {
    display: flex;
    flex-direction: column;
    margin: auto;
    max-width: 1360px;
    height: 100dvh;
    background: transparent;
    color: #263640;
    font: 14px Inter, sans-serif;
  }
  header, footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 20px;
    padding: 12px 20px;
    line-height: 1.5;
  }
  header p { margin: 0; flex: 1 1 520px; }
  nav { display: flex; gap: 18px; font-weight: 700; }
  a { color: #075e7e; text-underline-offset: 3px; }
  #root { min-height: 0; overflow: hidden; border-radius: 14px; }
  footer { font-size: 12px; }
  @media (prefers-color-scheme: dark) {
    html { background: #080f13; }
    body { color: #bdd0d3; }
    a { color: #7fddf7; }
  }
  @media (max-width: 600px) {
    header, footer { padding: 8px 14px; font-size: 12px; }
  }
</style>`;

const page = readFileSync('dist/index.html', 'utf8')
  .replace('</head>', styles + '</head>')
  .replace('<body>', `<body>
    <header>
      <p>The same React source runs here through React Strict DOM and the browser DOM. The desktop downloads use a Rust/wgpu host.</p>
      <nav><a href="${github}/releases/latest">Desktop downloads</a><a href="${github}">Repository</a></nav>
    </header>`)
  .replace('</body>', `<footer>
    <span>Built from <a href="${github}/commit/${sha}">${sha.slice(0, 7)}</a> by <a href="${github}/actions/runs/${run}">CI run ${run}</a></span>
  </footer></body>`);
writeFileSync('dist/index.html', page);
