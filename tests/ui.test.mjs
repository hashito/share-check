// 画面の部品と、商標・文言の決まりを確かめる（node --test）
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { card, esc, summary, defaultSelection, baseName } from '../src/view.js';
import { STRINGS, setLang, resolveLang, t } from '../src/i18n.js';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');

const report = {
  path: 'C:\\Users\\a\\見積.xlsx',
  fileName: '見積<b>.xlsx',
  kind: 'sheet',
  kindLabel: '表計算',
  error: null,
  findings: [
    { id: 'props-personal', level: 'personal', title: '作成者などの名前', detail: 'd', items: ['作成者: <script>alert(1)</script>'], more: 0, removable: true, defaultOn: true, howTo: null },
    { id: 'props-other', level: 'info', title: 'タイトル', detail: 'd', items: [], more: 0, removable: true, defaultOn: false, howTo: null },
    { id: 'hidden-sheets', level: 'hidden', title: '非表示のシート', detail: 'd', items: ['「原価」'], more: 3, removable: false, defaultOn: false, howTo: '再表示で確かめる' },
  ],
};

test('ファイルから読んだ値は必ずエスケープする', () => {
  const html = card(report, 0);
  assert.ok(!html.includes('<script>'));
  assert.ok(html.includes('&lt;script&gt;'));
  assert.ok(html.includes('見積&lt;b&gt;.xlsx'));
  assert.equal(esc(`"'&`), '&quot;&#39;&amp;');
});

test('最初から消す対象にするのは defaultOn の項目だけ', () => {
  assert.deepEqual([...defaultSelection(report)], ['props-personal']);
  const html = card(report, 0);
  assert.match(html, /data-finding="props-personal" checked/);
  assert.doesNotMatch(html, /data-finding="props-other" checked/);
  assert.match(html, /ほか 3 件/);
  assert.match(html, /自分で直す方法/);
});

test('状態の表示', () => {
  assert.equal(summary({ ...report, findings: [] }).cls, 'st-ok');
  assert.equal(summary(report).text, '気をつけたい情報が 3 件あります');
  assert.equal(summary({ ...report, error: 'x' }).cls, 'st-error');
  const none = card(report, 0, { selected: new Set() });
  assert.match(none, /data-clean="0" disabled/);
  assert.equal(baseName('C:\\a\\b\\c_共有用.xlsx'), 'c_共有用.xlsx');
});

test('作ったあとはボタンを消して結果を出す', () => {
  const html = card(report, 0, { selected: new Set(['props-personal']), result: { output: 'C:\\a\\見積_共有用.xlsx', after: { findings: [report.findings[2]] } } });
  assert.doesNotMatch(html, /data-clean=/);
  assert.match(html, /見積_共有用\.xlsx/);
  assert.match(html, /非表示のシート/);
});

// 商標: アプリの画面（と Store のスクリーンショット）には他社の製品名・ロゴを出さない。
// Store の説明文で「対応している」と書くのは可（store/ の文書はこのテストの対象外）
test('画面のファイルに他社の製品名を書かない', () => {
  const dir = join(root, 'src');
  const banned = /\b(Microsoft|Excel|PowerPoint|Word|Office|Outlook|Windows Office)\b|エクセル|パワポ|パワーポイント|(?<!パス|キー)ワード/;
  for (const f of readdirSync(dir).filter((f) => /\.(js|html|css)$/.test(f))) {
    const text = readFileSync(join(dir, f), 'utf8');
    const hit = text.match(banned);
    assert.equal(hit, null, `${f} に「${hit?.[0]}」があります`);
  }
  for (const f of readdirSync(join(root, 'src-tauri', 'src'))) {
    const text = readFileSync(join(root, 'src-tauri', 'src', f), 'utf8')
      .split('\n')
      .filter((l) => !l.trim().startsWith('//') && !l.includes('#[cfg(test)]'))
      .join('\n');
    // Rust 側は画面に出す文字列（日本語を含む "…"）と、tr!/trf! の英語の文字列を見る
    const english = [...text.matchAll(/trf?!\(\s*"(?:[^"\\]|\\.)*",\s*"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
    assert.ok(f !== 'office.rs' || english.length > 50, `${f} の英語の文字列が見つからない`);
    for (const s of [...(text.match(/"[^"\n]*[ぁ-んァ-ン一-龥][^"\n]*"/g) ?? []), ...english]) {
      assert.doesNotMatch(s, banned, `${f}: ${s}`);
    }
  }
});

test('日本語と英語の表に同じ項目がそろっている', () => {
  const ja = Object.keys(STRINGS.ja).sort();
  const en = Object.keys(STRINGS.en).filter((k) => k !== 'stWarn1').sort();
  assert.deepEqual(en, ja);
  for (const [k, v] of Object.entries(STRINGS.en)) {
    assert.doesNotMatch(v, /[ぁ-んァ-ン一-龥]/, `en.${k} に日本語が残っています`);
  }
});

test('言語の決め方: 選んだものを優先し、Windows に合わせるときは日本語以外を英語にする', () => {
  assert.equal(resolveLang('ja', 'en-US'), 'ja');
  assert.equal(resolveLang('en', 'ja'), 'en');
  assert.equal(resolveLang('auto', 'ja', 'en-US'), 'ja');
  assert.equal(resolveLang('auto', null, 'ja-JP'), 'ja');
  assert.equal(resolveLang('auto', 'en', 'ja-JP'), 'en');
  assert.equal(resolveLang('auto', null, 'de-DE'), 'en');
  assert.equal(resolveLang(null, null, undefined), 'en');
});

test('英語の画面', () => {
  setLang('en');
  try {
    assert.equal(summary(report).text, '3 items need your attention');
    assert.equal(summary({ ...report, findings: [report.findings[0]] }).text, '1 item needs your attention');
    const html = card(report, 0);
    assert.match(html, /Remove from the copy/);
    assert.match(html, /3 more/);
    assert.match(html, /How to fix it yourself/);
    assert.match(html, /Create a copy without the checked items/);
    assert.ok(!html.includes('<script>'));
    assert.doesNotMatch(html.replace(/作成者などの名前|非表示のシート|再表示で確かめる|見積|作成者|タイトル|原価|表計算|「|」/g, ''), /[ぁ-んァ-ン一-龥]/);
    const done = card(report, 0, { selected: new Set(['props-personal']), result: { output: 'C:\\a\\quote_share.xlsx', after: { findings: [report.findings[2]] } } });
    assert.match(done, /Copy created: <strong>quote_share\.xlsx<\/strong>/);
    assert.match(done, /Open folder/);
    assert.equal(t('more', { n: 2 }), '2 more');
  } finally {
    setLang('ja');
  }
  assert.equal(summary(report).text, '気をつけたい情報が 3 件あります');
});
