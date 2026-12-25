// 同梱される OSS（Rust クレート）のライセンス一覧を src/licenses.json に書き出す。
// 使い方: npm run licenses（依存を変えたら打ち直してコミットする。npm test で古いと落ちる）
// - cargo metadata の依存グラフを、アプリ本体から「通常の依存」だけたどる（build / dev 依存は EXE に入らないので除く）
// - Windows x64 向けに入るものだけ（--filter-platform）
// - ライセンス本文は各クレートの LICENSE* / COPYING* / NOTICE* を読む。同じ本文はまとめる
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const manifest = join(root, 'src-tauri', 'Cargo.toml');
const meta = JSON.parse(
  execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc', '--manifest-path', manifest], {
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
  })
);

const pkgs = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const rootId = meta.resolve.root;

// 通常依存だけをたどる
const seen = new Set();
const stack = [rootId];
while (stack.length) {
  const id = stack.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  for (const d of nodes.get(id)?.deps ?? []) {
    if (d.dep_kinds.some((k) => k.kind === null)) stack.push(d.pkg);
  }
}
seen.delete(rootId);

const LICENSE_FILE = /^(licen[cs]e|copying|notice|unlicense)([-_.].*)?$/i;
const texts = new Map(); // hash -> text
const crates = [];
for (const id of seen) {
  const p = pkgs.get(id);
  const dir = dirname(p.manifest_path);
  const files = [];
  let names = [];
  try {
    names = readdirSync(dir).filter((f) => LICENSE_FILE.test(f)).sort();
  } catch {}
  if (p.license_file) names.push(p.license_file);
  for (const f of [...new Set(names)]) {
    let body;
    try {
      body = readFileSync(join(dir, f), 'utf8').replace(/\r\n/g, '\n').trim();
    } catch {
      continue;
    }
    if (!body) continue;
    const h = createHash('sha256').update(body).digest('hex').slice(0, 16);
    texts.set(h, body);
    files.push({ file: f.split(/[\\/]/).pop(), text: h });
  }
  crates.push({
    name: p.name,
    version: p.version,
    license: p.license || (p.license_file ? 'ファイル参照' : '不明'),
    authors: p.authors.map((a) => a.replace(/\s*<[^>]*>/, '')).filter(Boolean),
    repository: /^https:\/\//.test(p.repository || '') ? p.repository : null,
    files,
  });
}
// 本文ファイルを同梱していないクレートには、MIT の定型文（著作者入り）を付ける
const MIT = (who) => `MIT License

Copyright (c) ${who}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;
// Apache-2.0 の条文は、ほかのクレートが同梱している LICENSE-APACHE を使い回す
const apache = [...texts].find(([, t]) => /Apache License\s+Version 2\.0, January 2004/.test(t) && t.length > 9000)?.[0];
const mpl = [...texts].find(([, t]) => /Mozilla Public License Version 2\.0/.test(t))?.[0];
for (const c of crates) {
  if (c.files.length) continue;
  // 同じリポジトリのクレート（例: alloc-stdlib と alloc-no-stdlib）が本文を持っていれば、それを使う
  const sib = c.repository && crates.find((o) => o !== c && o.repository === c.repository && o.files.length);
  if (sib) {
    c.files.push(...sib.files.map((f) => ({ file: `${f.file}（${sib.name} と共通）`, text: f.text })));
    continue;
  }
  if (/MPL-2\.0/.test(c.license) && mpl) c.files.push({ file: 'MPL-2.0（条文）', text: mpl });
  if (/\bMIT\b/.test(c.license)) {
    const body = MIT(c.authors.join(', ') || `the ${c.name} authors`);
    const h = createHash('sha256').update(body).digest('hex').slice(0, 16);
    texts.set(h, body);
    c.files.push({ file: 'MIT（定型文）', text: h });
  }
  if (/Apache-2\.0/.test(c.license) && apache) c.files.push({ file: 'Apache-2.0（条文）', text: apache });
}
crates.sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));

const out = {
  // 生成物。手で直さない
  generatedBy: 'scripts/gen-licenses.mjs',
  lockHash: createHash('sha256').update(readFileSync(join(root, 'src-tauri', 'Cargo.lock'))).digest('hex').slice(0, 16),
  crates,
  texts: Object.fromEntries([...texts].sort()),
};
const dest = join(root, 'src', 'licenses.json');
const json = JSON.stringify(out) + '\n';
if (process.argv.includes('--check')) {
  let cur = '';
  try {
    cur = readFileSync(dest, 'utf8');
  } catch {}
  if (cur !== json) {
    console.error('src/licenses.json が依存と合っていません。npm run licenses で作り直してコミットしてください。');
    process.exit(1);
  }
  console.log(`OSS ライセンス一覧は最新です（${crates.length} 件）。`);
  process.exit(0);
}
writeFileSync(dest, json);

const noText = crates.filter((c) => !c.files.length).map((c) => c.name);
console.log(`クレート ${crates.length} 件、本文 ${texts.size} 種類を src/licenses.json に書きました。`);
if (noText.length) console.log(`本文ファイルが無いクレート（ライセンス名だけ表示）: ${noText.join(', ')}`);
