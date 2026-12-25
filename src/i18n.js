// 画面の文字（日本語 / 英語）。DOM や localStorage には触らない（node --test で確かめられる）。
// ファイルを調べた結果の文字（見出し・説明・直し方）は Rust 側が言語に合わせて返す（src-tauri/src/i18n.rs）。
// 決まり: 他社の製品名はどちらの言語でも書かない（tests/ui.test.mjs が確かめる）。

export const STRINGS = {
  ja: {
    appName: '共有前かんたんチェック',
    tagline: 'ファイルを人に渡す前に、残っている名前や見えない中身を確かめます',
    pickFiles: 'ファイルを選ぶ',
    clearList: '一覧を空にする',
    dropTitle: 'ここにファイルをドラッグ',
    dropText: '表計算（.xlsx）・プレゼン（.pptx）・文書（.docx）に対応。フォルダごとでも大丈夫です',
    point1: '<strong>何を調べる？</strong>作成者・最終更新者の名前、保存したフォルダの場所、隠したシートや行、発表者ノート、コメント、変更履歴など',
    point2: '<strong>どうなる？</strong>消せるものは、消した「共有用のコピー」を作ります。元のファイルは書き換えません',
    point3: '<strong>安心して使える？</strong>ファイルはこのパソコンの中だけで調べます。インターネットには送りません',
    about: 'このアプリについて',
    licenses: 'オープンソース ライセンス',
    close: '閉じる',
    dropping: 'ここで離すと調べます',
    langLabel: '表示言語',
    langAuto: 'Windows に合わせる',
    scanning: '調べています…',
    noSupported: '対応しているファイル（.xlsx / .pptx / .docx など）が見つかりませんでした',
    // 一覧
    lvPersonal: '名前・場所',
    lvHidden: '見えない中身',
    lvInfo: '念のため',
    stError: '調べられませんでした',
    stOk: '気になる情報は見つかりませんでした',
    stWarn: '気をつけたい情報が {n} 件あります',
    more: 'ほか {n} 件',
    removeFromCopy: 'コピーから消す',
    howTo: '自分で直す方法',
    done: 'コピーを作りました: {name}（元のファイルはそのままです）',
    openFolder: 'フォルダを開く',
    left: 'コピーにも残っている項目（{titles}）は、上の「自分で直す方法」で確かめてください。',
    listSep: '、',
    making: '作っています…',
    makeCopy: 'チェックした項目を消したコピーを作る',
    removeFromList: '一覧から外す',
    // ダイアログ
    version: '版 {v}　© 2026 株式会社ハシトシステム',
    aboutBody: `<h3>調べること・消せること</h3>
    <ul>
      <li>コピーから消せる: 作成者・最終更新者・会社などのプロパティ、ユーザー設定のプロパティ、保存時の縮小画像、保存したフォルダの場所、ひな形の場所、発表者ノート</li>
      <li>見つけて知らせる: 非表示のシート・行・列・スライド、コメント・メモ、変更履歴、隠し文字、外部へのリンク、埋め込まれたファイル、マクロ</li>
    </ul>
    <h3>プライバシー</h3>
    <p>ファイルはこのパソコンの中だけで調べます。アプリはインターネットに接続せず、ファイルの中身や利用状況を送ることはありません。詳しくは <span class="url">https://hashitosystem.com/privacy/</span> をご覧ください。</p>
    <h3>ご注意</h3>
    <p>すべての情報を見つけられるとは限りません。大切なファイルは、渡す前にご自身でも中身を確かめてください。</p>`,
    licRead: 'ライセンス一覧を読めませんでした。',
    licIntro: 'このアプリは次のオープンソース ソフトウェアを使っています（{n} 件）。',
  },
  en: {
    appName: 'Share Check',
    tagline: 'Before you share a file, check it for leftover names and hidden content',
    pickFiles: 'Choose files',
    clearList: 'Clear list',
    dropTitle: 'Drag files here',
    dropText: 'Works with spreadsheets (.xlsx), presentations (.pptx) and documents (.docx). You can drop a whole folder too',
    point1: '<strong>What does it check?</strong>Author and last-modified-by names, the folder where the file was saved, hidden sheets and rows, speaker notes, comments, tracked changes and more',
    point2: '<strong>What happens?</strong>It makes a “copy for sharing” with the removable items taken out. Your original file is never changed',
    point3: '<strong>Is it safe?</strong>Files are checked only on this PC. Nothing is sent over the internet',
    about: 'About this app',
    licenses: 'Open source licenses',
    close: 'Close',
    dropping: 'Drop to check',
    langLabel: 'Language',
    langAuto: 'Match Windows',
    scanning: 'Checking…',
    noSupported: 'No supported files (.xlsx / .pptx / .docx and similar) were found',
    lvPersonal: 'Names & places',
    lvHidden: 'Hidden content',
    lvInfo: 'Just in case',
    stError: 'Could not be checked',
    stOk: 'Nothing to worry about was found',
    stWarn: '{n} items need your attention',
    stWarn1: '1 item needs your attention',
    more: '{n} more',
    removeFromCopy: 'Remove from the copy',
    howTo: 'How to fix it yourself',
    done: 'Copy created: {name} (your original file is unchanged)',
    openFolder: 'Open folder',
    left: 'Some items are still in the copy ({titles}). Check them using “How to fix it yourself” above.',
    listSep: ', ',
    making: 'Creating…',
    makeCopy: 'Create a copy without the checked items',
    removeFromList: 'Remove from list',
    version: 'Version {v}　© 2026 Hashito System Inc.',
    aboutBody: `<h3>What it checks and removes</h3>
    <ul>
      <li>Removes from the copy: author, last modified by, company and other properties, custom properties, saved thumbnail, saved folder location, template location, speaker notes</li>
      <li>Finds and tells you about: hidden sheets, rows, columns and slides, comments and notes, tracked changes, hidden text, external links, embedded files, macros</li>
    </ul>
    <h3>Privacy</h3>
    <p>Files are checked only on this PC. The app does not connect to the internet and never sends file contents or usage data. For details, see <span class="url">https://hashitosystem.com/privacy/</span>.</p>
    <h3>Please note</h3>
    <p>Not every piece of information can be found. Before you share an important file, please check its contents yourself as well.</p>`,
    licRead: 'Could not read the license list.',
    licIntro: 'This app uses the following open source software ({n} items).',
  },
};

/** 選べる言語。auto = Windows の表示言語に合わせる */
export const CHOICES = ['ja', 'en', 'auto'];
export const STORAGE_KEY = 'share-check.lang';

let lang = 'ja';
export const getLang = () => lang;
export function setLang(l) {
  lang = l === 'en' ? 'en' : 'ja';
}

/** 画面で選んだもの（ja / en / auto）と Windows・ブラウザーの言語から、使う言語を決める。日本語以外は英語 */
export function resolveLang(choice, ...system) {
  if (choice === 'ja' || choice === 'en') return choice;
  const s = system.find((x) => typeof x === 'string' && x) ?? '';
  return s.toLowerCase().startsWith('ja') ? 'ja' : 'en';
}

/** 文字を引く。{name} は vars の値で埋める（値はエスケープしないので、ファイルから読んだ値は先に esc() を通す） */
export function t(key, vars = {}) {
  const table = STRINGS[lang];
  let s = table[key] ?? STRINGS.ja[key] ?? key;
  if (key === 'stWarn' && lang === 'en' && vars.n === 1) s = table.stWarn1;
  return s.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? ''));
}
