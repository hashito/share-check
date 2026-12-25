// Store 掲載用のスクリーンショットを撮る（1366x768 の PNG → store/screenshots/）
// 使い方: npm run screenshots                  日本語 → store/screenshots/
//         npm run screenshots -- --lang en     英語   → store/screenshots/en/
//         … --out <フォルダ>                    出力先を変える（見比べる用）
// - src/ をこのスクリプトの中の小さな Web サーバーで配り、ヘッドレスの Edge で開く
// - アプリのコマンド（window.__TAURI__）は、このスクリプトが架空のデータを返す偽物に差し替える（実在の人名・社名は使わない）
import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { readFile, mkdir, writeFile, rm } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const srcDir = join(root, 'src');
const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
};
const LANG = arg('--lang') === 'en' ? 'en' : 'ja';
const outDir = arg('--out') ?? join(root, 'store', 'screenshots', ...(LANG === 'en' ? ['en'] : []));
const W = 1366;
const H = 768;
const EDGE = ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Microsoft/Edge/Application/msedge.exe'].find(existsSync);
if (!EDGE) throw new Error('Microsoft Edge が見つかりません');


// ---------- アプリのコマンドの偽物（架空のデータ） ----------
function mockTauri(lang) {
  // 画面の言語はアプリと同じく localStorage の選択で決まる
  localStorage.setItem('share-check.lang', lang);
  const F = (id, level, title, detail, items, o = {}) => ({ id, level, title, detail, items, more: 0, removable: false, defaultOn: false, howTo: null, ...o });
  const ja = {};
  ja.sheet = {
    path: 'C:\\Users\\user\\Documents\\2027年度_見積書.xlsx', fileName: '2027年度_見積書.xlsx', kind: 'sheet', kindLabel: '表計算', error: null,
    findings: [
      F('props-personal', 'personal', '作成者などの名前', 'ファイルの「プロパティ」に、作った人・最後に保存した人・会社名が記録されています。受け取った人もエクスプローラーのプロパティで見られます。', ['作成者: 山本 一郎', '最終更新者: 高橋 さくら', '会社: サンプル商事株式会社'], { removable: true, defaultOn: true }),
      F('abs-path', 'personal', '保存したフォルダの場所', '最後に保存したパソコンのフォルダの場所が記録されています。ユーザー名や社内サーバー名が含まれることがあります。', ['C:\\Users\\yamamoto\\Documents\\営業部\\見積\\'], { removable: true, defaultOn: true }),
      F('hidden-sheets', 'hidden', '非表示のシート', '見えないようにしてあるシートがあります。受け取った人は再表示して中身を見られます。', ['「原価計算」'], { howTo: 'シート見出しを右クリックして「再表示」で中身を確かめ、不要ならシートごと削除してください。' }),
      F('hidden-rows', 'hidden', '非表示の行・列', '隠してある行や列があります。隠しただけでは中身は残っていて、受け取った人は再表示できます。', ['「見積」: 非表示の列 2'], { howTo: 'シート全体を選んで右クリック →「再表示」で中身を確かめ、不要なら行・列ごと削除してください。' }),
      F('props-other', 'info', 'タイトル・キーワードなどのプロパティ', 'タイトル、件名、キーワード、コメント、最後に印刷した日時などが記録されています。社内向けのメモが入っていないか確かめてください。', ['タイトル: 見積書（社内確認用）', 'キーワード: 値引き可'], { removable: true }),
    ],
  };
  ja.slides = {
    path: 'C:\\Users\\user\\Documents\\新サービスのご提案.pptx', fileName: '新サービスのご提案.pptx', kind: 'slides', kindLabel: 'プレゼン', error: null,
    findings: [
      F('notes', 'hidden', '発表者ノート', 'スライドの下に書いたノート（台本・メモ）が残っています。ファイルを渡すと相手も読めます。消すと、すべてのスライドのノートの文字が空になります。', ['スライド 3: ここで価格の話はしない。質問されたら次回に回す', 'スライド 7: 競合より 1 割安いことを強調'], { removable: true, defaultOn: true }),
      F('hidden-slides', 'hidden', '非表示のスライド', 'スライドショーでは飛ばされるスライドがあります。ファイルを開けば中身は見られます。', ['スライド 9', 'スライド 10'], { howTo: 'スライド一覧で薄く表示されているスライドを確かめ、不要なら削除してください。' }),
      F('comments', 'personal', 'コメント・メモ', 'やり取りのコメントやメモが残っています。書いた人の名前も一緒に記録されています。', ['4 件', '書いた人: 佐々木 健、山本 一郎'], { howTo: '「校閲」タブの「削除」から、スライド内のコメントをまとめて消せます。' }),
      F('props-personal', 'personal', '作成者などの名前', 'ファイルの「プロパティ」に、作った人・最後に保存した人・会社名が記録されています。', ['作成者: 佐々木 健'], { removable: true, defaultOn: true }),
    ],
  };
  ja.doc = { path: 'C:\\Users\\user\\Documents\\議事録.docx', fileName: '議事録.docx', kind: 'doc', kindLabel: '文書', error: null, findings: [] };
  // 英語の画面用（架空の人名・社名）。見出し・説明は Rust 側（src-tauri/src/office.rs）の英語と同じ
  const en = {};
  en.sheet = {
    path: 'C:\\Users\\user\\Documents\\FY2027_Quote.xlsx', fileName: 'FY2027_Quote.xlsx', kind: 'sheet', kindLabel: 'Spreadsheet', error: null,
    findings: [
      F('props-personal', 'personal', 'Author and other names', "The file's properties record who created it, who last saved it, and the company name. Anyone who receives the file can see them in File Explorer.", ['Author: Jamie Carter', 'Last modified by: Riley Brooks', 'Company: Sample Trading Ltd.'], { removable: true, defaultOn: true }),
      F('abs-path', 'personal', 'Saved folder location', 'The folder on the PC where the file was last saved is recorded. It may include your user name or internal server names.', ['C:\\Users\\jcarter\\Documents\\Sales\\Quotes\\'], { removable: true, defaultOn: true }),
      F('hidden-sheets', 'hidden', 'Hidden sheets', 'Some sheets are hidden. Recipients can unhide them and see their contents.', ['"Cost breakdown"'], { howTo: 'Right-click a sheet tab and choose "Unhide" to check the contents, then delete the sheet if it is not needed.' }),
      F('hidden-rows', 'hidden', 'Hidden rows and columns', 'Some rows or columns are hidden. Hiding does not remove the contents, and recipients can unhide them.', ['"Quote": hidden columns: 2'], { howTo: 'Select the whole sheet, right-click and choose "Unhide" to check the contents, then delete the rows or columns if they are not needed.' }),
      F('props-other', 'info', 'Title, keywords and other properties', 'The title, subject, keywords, comments, last printed date and more are recorded. Check that no internal notes are included.', ['Title: Quote (internal review)', 'Keywords: discount OK'], { removable: true }),
    ],
  };
  en.slides = {
    path: 'C:\\Users\\user\\Documents\\New_Service_Proposal.pptx', fileName: 'New_Service_Proposal.pptx', kind: 'slides', kindLabel: 'Presentation', error: null,
    findings: [
      F('notes', 'hidden', 'Speaker notes', 'Notes written below the slides (scripts, memos) remain. Recipients can read them. Removing them clears the note text on every slide.', ["Slide 3: Don't talk about pricing here. If asked, save it for next time", 'Slide 7: Stress that we are 10% cheaper than competitors'], { removable: true, defaultOn: true }),
      F('hidden-slides', 'hidden', 'Hidden slides', 'Some slides are skipped in the slide show. Anyone who opens the file can still see them.', ['Slide 9', 'Slide 10'], { howTo: 'Check the slides shown faded in the slide list, and delete them if they are not needed.' }),
      F('comments', 'personal', 'Comments and notes', 'Comments and notes from discussions remain, along with the names of the people who wrote them.', ['4 comments', 'Written by: Morgan Lee, Jamie Carter'], { howTo: 'Use "Delete" on the "Review" tab to delete all comments in the presentation at once.' }),
      F('props-personal', 'personal', 'Author and other names', "The file's properties record who created it, who last saved it, and the company name.", ['Author: Morgan Lee'], { removable: true, defaultOn: true }),
    ],
  };
  en.doc = { path: 'C:\\Users\\user\\Documents\\Meeting_Minutes.docx', fileName: 'Meeting_Minutes.docx', kind: 'doc', kindLabel: 'Document', error: null, findings: [] };
  const all = lang === 'en' ? en : ja;
  const suffix = lang === 'en' ? '_share' : '_共有用';
  const listeners = {};
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        await new Promise((r) => setTimeout(r, 150));
        if (cmd === 'pick_files') return window.__pick || [];
        if (cmd === 'inspect_files') return args.paths.map((p) => all[p]);
        if (cmd === 'clean_file') {
          const r = Object.values(all).find((x) => x.path === args.path);
          return { output: r.path.replace(/(\.\w+)$/, `${suffix}$1`), removed: args.remove, after: { ...r, findings: r.findings.filter((f) => !args.remove.includes(f.id)) } };
        }
        if (cmd === 'system_language') return lang;
        return null;
      },
    },
    event: { listen: async (n, f) => ((listeners[n] = f), () => {}) },
    app: { getVersion: async () => '0.2.0' },
  };
}

// ---------- src/ を配る ----------
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.json': 'application/json', '.png': 'image/png' };
const server = createServer(async (req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^[\\/]+/, '') || 'index.html';
  const file = join(srcDir, path);
  if (!file.startsWith(srcDir)) return res.writeHead(403).end();
  try {
    const body = await readFile(file);
    res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream' }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}/index.html?shot`;

// ---------- Edge を開く ----------
const profile = join(tmpdir(), `share-check-shots-${process.pid}`);
const port = 9300 + (process.pid % 500);
const edge = spawn(EDGE, ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, `--window-size=${W},${H}`, '--hide-scrollbars', `--lang=${LANG === 'en' ? 'en-US' : 'ja-JP'}`, 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let target;
for (let i = 0; i < 50 && !target; i++) {
  await sleep(200);
  try {
    target = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((t) => t.type === 'page');
  } catch {}
}
if (!target) throw new Error('Edge の DevTools につながりません');

const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r, j) => ((ws.onopen = r), (ws.onerror = j)));
let seq = 0;
const waits = new Map();
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && waits.has(d.id)) {
    const { ok, ng } = waits.get(d.id);
    waits.delete(d.id);
    d.error ? ng(new Error(JSON.stringify(d.error))) : ok(d.result);
  }
};
const cdp = (method, params = {}) =>
  new Promise((ok, ng) => {
    const id = ++seq;
    waits.set(id, { ok, ng });
    ws.send(JSON.stringify({ id, method, params }));
  });
// Edge は起動し直して親プロセスが変わることがあり、edge.kill() だけでは残る。途中で失敗したときも CDP で閉じる
const closeEdge = () => Promise.race([cdp('Browser.close').catch(() => {}), sleep(10000)]);
process.on('uncaughtException', async (e) => {
  console.error(e);
  await closeEdge();
  process.exit(1);
});
const run = async (js) => {
  const r = await cdp('Runtime.evaluate', { expression: `(async () => { ${js} })()`, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(`画面の操作に失敗: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
  return r.result.value;
};

await cdp('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 1, mobile: false });
await cdp('Page.enable');
await cdp('Page.addScriptToEvaluateOnNewDocument', { source: `(${mockTauri.toString()})(${JSON.stringify(LANG)});` });


const wait = 'const w = (ms) => new Promise((r) => setTimeout(r, ms));';
const pick = (ids) => `${wait} window.__pick = ${JSON.stringify(ids)}; document.querySelector('#pick').click(); await w(600);`;
const SCENES = [
  ['01-start', 'ファイルをドラッグするだけ', ''],
  ['02-sheet', '名前・フォルダの場所・隠したシートを一覧に', pick(['sheet'])],
  ['03-slides', '発表者ノートや非表示のスライドも', pick(['slides']) + ` window.scrollTo(0, 0);`],
  ['04-done', '消したコピーを作る', pick(['sheet', 'doc']) + ` document.querySelector('[data-clean="0"]').click(); await w(600); document.querySelector('.done').scrollIntoView({ block: 'center' });`],
];

await mkdir(outDir, { recursive: true });
for (const [name, caption, steps] of SCENES) {
  await cdp('Page.navigate', { url: base });
  await sleep(1200);
  if (steps) await run(steps);
  await sleep(300);
  const y = await run('return window.scrollY;');
  const { data } = await cdp('Page.captureScreenshot', { format: 'png', clip: { x: 0, y, width: W, height: H, scale: 1 } });
  await writeFile(join(outDir, `${name}.png`), Buffer.from(data, 'base64'));
  console.log(`${name}.png  ${caption}`);
}

await closeEdge();
ws.close();
edge.kill();
server.close();
await sleep(500);
await rm(profile, { recursive: true, force: true }).catch(() => {});
console.log(`${SCENES.length} 枚を ${outDir} に保存しました（${W}x${H}）`);
