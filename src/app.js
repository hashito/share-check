// 画面の動き。表示は view.js で組み立てる
import { card, esc, defaultSelection } from './view.js';
import { t, setLang, getLang, resolveLang, STORAGE_KEY, CHOICES } from './i18n.js';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
/** @type {{report: any, selected: Set<string>, busy?: boolean, result?: any, error?: string}[]} */
let items = [];
let scanning = false;

function render() {
  const list = $('list');
  const has = items.length > 0 || scanning;
  $('drop').hidden = has;
  list.hidden = !has;
  $('clear').hidden = !items.length;
  list.innerHTML =
    items.map((it, i) => card(it.report, i, it)).join('') + (scanning ? `<p class="scanning"><span class="spin"></span>${t('scanning')}</p>` : '');
}

async function inspect(paths) {
  if (!paths?.length) return;
  // すでに一覧にあるファイルは調べ直して置き換える
  scanning = true;
  render();
  try {
    const reports = await invoke('inspect_files', { paths, lang: getLang() });
    for (const r of reports) {
      const it = { report: r, selected: defaultSelection(r) };
      const at = items.findIndex((x) => x.report.path.toLowerCase() === r.path.toLowerCase());
      if (at >= 0) items[at] = it;
      else items.push(it);
    }
    if (!reports.length) toast(t('noSupported'));
  } catch (e) {
    toast(String(e));
  } finally {
    scanning = false;
    render();
  }
}

async function pick() {
  try {
    await inspect(await invoke('pick_files', { lang: getLang() }));
  } catch (e) {
    toast(String(e));
  }
}

async function clean(i) {
  const it = items[i];
  if (!it || it.busy) return;
  it.busy = true;
  it.error = undefined;
  render();
  try {
    it.result = await invoke('clean_file', { path: it.report.path, remove: [...it.selected], lang: getLang() });
  } catch (e) {
    it.error = String(e);
  } finally {
    it.busy = false;
    render();
  }
}

$('list').addEventListener('change', (e) => {
  const cb = e.target.closest('input[data-finding]');
  if (!cb) return;
  const i = Number(cb.closest('[data-card]').dataset.card);
  const it = items[i];
  if (cb.checked) it.selected.add(cb.dataset.finding);
  else it.selected.delete(cb.dataset.finding);
  render();
});

$('list').addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  if (b.dataset.clean !== undefined) clean(Number(b.dataset.clean));
  else if (b.dataset.remove !== undefined) {
    items.splice(Number(b.dataset.remove), 1);
    render();
  } else if (b.dataset.open !== undefined) {
    const it = items[Number(b.dataset.open)];
    invoke('show_in_folder', { path: it.result.output, lang: getLang() }).catch((err) => toast(String(err)));
  }
});

$('pick').addEventListener('click', pick);
$('add').addEventListener('click', pick);
$('clear').addEventListener('click', () => {
  items = [];
  render();
});

// ドラッグ＆ドロップ（Windows から渡されるのはファイルのパスだけ）
listen('tauri://drag-enter', () => ($('dropping').hidden = false));
listen('tauri://drag-leave', () => ($('dropping').hidden = true));
listen('tauri://drag-drop', (ev) => {
  $('dropping').hidden = true;
  inspect(ev.payload?.paths ?? []);
});

function toast(msg) {
  const t = document.createElement('div');
  t.className = 'toast';
  t.textContent = msg;
  document.body.append(t);
  setTimeout(() => t.remove(), 6000);
}

// ---------- ダイアログ
function openDialog(html) {
  $('dlg-body').innerHTML = html;
  $('dlg').showModal();
}

$('about').addEventListener('click', async () => {
  let version = '';
  try {
    version = await window.__TAURI__.app.getVersion();
  } catch {}
  openDialog(`<h2>${t('appName')}</h2>
    <p class="muted">${t('version', { v: esc(version) })}</p>
    ${t('aboutBody')}`);
});

let lic;
$('lic').addEventListener('click', async () => {
  try {
    lic ??= await (await fetch('licenses.json')).json();
  } catch {
    openDialog(`<p>${t('licRead')}</p>`);
    return;
  }
  const rows = lic.crates
    .map(
      (c) => `<details><summary>${esc(c.name)} ${esc(c.version)} <span class="muted">${esc(c.license)}</span></summary>
      ${c.files.map((f) => `<p class="muted">${esc(f.file)}</p><pre>${esc(lic.texts[f.text] ?? '')}</pre>`).join('')}</details>`
    )
    .join('');
  openDialog(`<h2>${t('licenses')}</h2><p class="muted">${t('licIntro', { n: lic.crates.length })}</p>${rows}`);
});

// ---------- 表示言語（日本語 / English / Windows に合わせる）
// 選んだものは localStorage に残す。「Windows に合わせる」は Rust 側で Windows の表示言語を調べ、
// 取れないときは WebView2 の navigator.language を使う。日本語以外の Windows は英語で出す
let choice = 'auto';
let systemLang = null;
try {
  const saved = localStorage.getItem(STORAGE_KEY);
  if (CHOICES.includes(saved)) choice = saved;
} catch {}

/** 画面の固定の文字を今の言語に差し替える */
function applyTexts() {
  const lang = getLang();
  document.documentElement.lang = lang;
  document.title = t('appName');
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = t(el.dataset.i18n);
  for (const el of document.querySelectorAll('[data-i18n-html]')) el.innerHTML = t(el.dataset.i18nHtml);
  for (const el of document.querySelectorAll('[data-i18n-aria]')) el.setAttribute('aria-label', t(el.dataset.i18nAria));
  $('lang').value = choice;
  invoke('set_window_language', { lang }).catch(() => {});
}

/** 一覧にあるファイルの結果（Rust が返した見出し・説明）を、新しい言語で調べ直す。チェックはそのまま */
async function refreshReports() {
  if (!items.length) return;
  const paths = items.map((it) => it.report.path);
  const outs = items.filter((it) => it.result).map((it) => it.result.output);
  try {
    const reports = await invoke('inspect_files', { paths: [...paths, ...outs], lang: getLang() });
    const byPath = new Map(reports.map((r) => [r.path.toLowerCase(), r]));
    for (const it of items) {
      it.report = byPath.get(it.report.path.toLowerCase()) ?? it.report;
      if (it.result) it.result.after = byPath.get(it.result.output.toLowerCase()) ?? it.result.after;
    }
  } catch {}
  render();
}

async function useLanguage() {
  const before = getLang();
  setLang(resolveLang(choice, systemLang, navigator.language));
  applyTexts();
  render();
  if (getLang() !== before) await refreshReports();
}

$('lang').addEventListener('change', (e) => {
  choice = CHOICES.includes(e.target.value) ? e.target.value : 'auto';
  try {
    localStorage.setItem(STORAGE_KEY, choice);
  } catch {}
  useLanguage();
});

// まず手元で分かる言語ですぐ出し、Windows の表示言語が分かったら合わせ直す
setLang(resolveLang(choice, navigator.language));
applyTexts();
render();
invoke('system_language')
  .then((l) => {
    systemLang = typeof l === 'string' ? l : null;
    return useLanguage();
  })
  .catch(() => {});
