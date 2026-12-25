//! 表計算（.xlsx）・プレゼン（.pptx）・文書（.docx）ファイルを調べ、共有前に気をつけたい情報を一覧にする。
//! 消せるものは消したコピーを作る（元のファイルには触らない）。
//!
//! - ファイルは ZIP として開くだけで、中身を外に書き出す（展開する）ことはしない
//! - 読む量に上限を置く（壊れたファイルや ZIP 爆弾で固まらないように）
//! - 書き換えない部品は、圧縮されたまま丸ごと写す

use crate::i18n;
use crate::xml::{self, attr};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// 1 つの部品（XML）として読む上限
const PART_LIMIT: u64 = 64 * 1024 * 1024;
/// 1 ファイルで読む量の合計の上限
const TOTAL_LIMIT: u64 = 768 * 1024 * 1024;
/// ZIP の中の部品の数の上限
const ENTRY_LIMIT: usize = 50_000;
/// 一覧に並べる値の数の上限（多すぎると画面が読めない）
const ITEM_LIMIT: usize = 30;

pub const EXTENSIONS: &[&str] = &["xlsx", "xlsm", "pptx", "pptm", "docx", "docm"];

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: &'static str,
    /// personal = 名前など個人につながる / hidden = 見えにくい中身 / info = 念のため
    pub level: &'static str,
    pub title: String,
    pub detail: String,
    pub items: Vec<String>,
    pub more: usize,
    pub removable: bool,
    pub default_on: bool,
    pub how_to: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub path: String,
    pub file_name: String,
    pub kind: &'static str,
    pub kind_label: &'static str,
    pub findings: Vec<Finding>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Sheet,
    Slides,
    Doc,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::Sheet => "sheet",
            Kind::Slides => "slides",
            Kind::Doc => "doc",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Kind::Sheet => tr!("表計算", "Spreadsheet"),
            Kind::Slides => tr!("プレゼン", "Presentation"),
            Kind::Doc => tr!("文書", "Document"),
        }
    }
}

// ---------------------------------------------------------------- 部品の読み出し

pub struct Pkg<R: Read + std::io::Seek> {
    zip: ZipArchive<R>,
    names: Vec<String>,
    used: u64,
}

impl<R: Read + std::io::Seek> Pkg<R> {
    pub fn open(reader: R) -> Result<Self, String> {
        let zip = ZipArchive::new(reader).map_err(|_| {
            tr!("ファイルの中身を読めませんでした。壊れているか、パスワード付き、または古い形式（.xls / .ppt / .doc）の可能性があります", "Could not read the file. It may be damaged, password-protected, or in an old format (.xls / .ppt / .doc).").to_string()
        })?;
        if zip.len() > ENTRY_LIMIT {
            return Err(tr!(
                "ファイルの中の部品が多すぎるため、調べるのをやめました",
                "Stopped checking: the file contains too many parts."
            )
            .into());
        }
        let names = (0..zip.len())
            .filter_map(|i| {
                zip.name_for_index(i)
                    .and_then(|r| r.ok())
                    .map(|c| c.into_owned())
            })
            .collect();
        Ok(Self {
            zip,
            names,
            used: 0,
        })
    }

    fn has(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name)
    }

    fn matching(&self, f: impl Fn(&str) -> bool) -> Vec<String> {
        let mut v: Vec<String> = self.names.iter().filter(|n| f(n)).cloned().collect();
        v.sort_by(|a, b| natural_key(a).cmp(&natural_key(b)));
        v
    }

    /// 部品を文字列で読む。無ければ None
    fn read(&mut self, name: &str) -> Result<Option<String>, String> {
        let Some(idx) = self.zip.index_for_name(name) else {
            return Ok(None);
        };
        let f = self.zip.by_index(idx).map_err(|e| {
            trf!(
                "「{name}」を読めませんでした（{e}）",
                "Could not read \"{name}\" ({e})"
            )
        })?;
        let mut buf = Vec::new();
        f.take(PART_LIMIT + 1).read_to_end(&mut buf).map_err(|e| {
            trf!(
                "「{name}」を読めませんでした（{e}）",
                "Could not read \"{name}\" ({e})"
            )
        })?;
        if buf.len() as u64 > PART_LIMIT {
            return Err(trf!(
                "「{name}」が大きすぎるため、調べるのをやめました",
                "Stopped checking: \"{name}\" is too large."
            ));
        }
        self.used += buf.len() as u64;
        if self.used > TOTAL_LIMIT {
            return Err(tr!(
                "ファイルが大きすぎるため、調べるのをやめました",
                "Stopped checking: the file is too large."
            )
            .into());
        }
        match String::from_utf8(buf) {
            Ok(s) => Ok(Some(s)),
            Err(e) => Ok(Some(String::from_utf8_lossy(e.as_bytes()).into_owned())),
        }
    }

    fn rels(&mut self, part: &str) -> Result<Vec<Rel>, String> {
        let Some(x) = self.read(&rels_path(part))? else {
            return Ok(Vec::new());
        };
        Ok(xml::elements(&x, "Relationship")?
            .into_iter()
            .map(|a| Rel {
                id: attr(&a, "Id").unwrap_or("").to_string(),
                kind: attr(&a, "Type").unwrap_or("").to_string(),
                target: attr(&a, "Target").unwrap_or("").to_string(),
                external: attr(&a, "TargetMode")
                    .is_some_and(|m| m.eq_ignore_ascii_case("External")),
            })
            .collect())
    }
}

#[derive(Debug, Clone)]
struct Rel {
    id: String,
    kind: String,
    target: String,
    external: bool,
}

impl Rel {
    fn is(&self, suffix: &str) -> bool {
        self.kind.ends_with(suffix)
    }
}

/// 部品 "xl/workbook.xml" の関係ファイル "xl/_rels/workbook.xml.rels"（ルートは "_rels/.rels"）
fn rels_path(part: &str) -> String {
    match part.rfind('/') {
        Some(i) => format!("{}/_rels/{}.rels", &part[..i], &part[i + 1..]),
        None if part.is_empty() => "_rels/.rels".into(),
        None => format!("_rels/{part}.rels"),
    }
}

/// 部品 base から見た相対パス target を、パッケージの中のパスにする
fn resolve(base: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or("");
    let mut parts: Vec<&str> = if let Some(abs) = target.strip_prefix('/') {
        return normalize(abs.split('/').collect());
    } else {
        base.split('/').collect()
    };
    parts.pop(); // base のファイル名を外す
    parts.extend(target.split('/'));
    normalize(parts)
}

fn normalize(parts: Vec<&str>) -> String {
    let mut out: Vec<&str> = Vec::new();
    for p in parts {
        match p {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => out.push(p),
        }
    }
    out.join("/")
}

/// "slide10.xml" が "slide9.xml" の後に来るように並べる
fn natural_key(s: &str) -> (String, u64) {
    let digits: String = s
        .chars()
        .rev()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let n: u64 = digits
        .chars()
        .rev()
        .collect::<String>()
        .parse()
        .unwrap_or(0);
    (
        s.trim_end_matches(|c: char| !c.is_ascii_digit())
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .to_string(),
        n,
    )
}

fn short(s: &str, n: usize) -> String {
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s
    }
}

fn limited(items: Vec<String>) -> (Vec<String>, usize) {
    let more = items.len().saturating_sub(ITEM_LIMIT);
    (items.into_iter().take(ITEM_LIMIT).collect(), more)
}

// ---------------------------------------------------------------- 調べる

/// 調べた結果と、消すときに使う場所の情報
#[derive(Default, Debug)]
pub struct Located {
    core: Option<String>,
    app: Option<String>,
    custom: Option<String>,
    thumbnail: Option<String>,
    workbook: Option<String>,
    notes: Vec<String>,
    settings: Option<String>,
}

pub fn kind_of(names: &[String]) -> Option<Kind> {
    let has = |n: &str| names.iter().any(|x| x == n);
    if has("xl/workbook.xml") {
        Some(Kind::Sheet)
    } else if has("ppt/presentation.xml") {
        Some(Kind::Slides)
    } else if has("word/document.xml") {
        Some(Kind::Doc)
    } else {
        None
    }
}

pub fn inspect_path(path: &Path) -> Report {
    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut rep = Report {
        path: path.to_string_lossy().into_owned(),
        file_name,
        kind: "",
        kind_label: "",
        findings: Vec::new(),
        error: None,
    };
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !EXTENSIONS.contains(&ext.as_str()) {
        rep.error =
            Some(tr!("対応していない種類のファイルです（.xlsx / .pptx / .docx などに対応）", "This file type is not supported (.xlsx / .pptx / .docx and similar files are supported).").into());
        return rep;
    }
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            rep.error = Some(trf!(
                "ファイルを開けませんでした（{e}）",
                "Could not open the file ({e})"
            ));
            return rep;
        }
    };
    if let Err(e) = (|| -> Result<(), String> {
        let mut head = [0u8; 4];
        let mut f = file.try_clone().map_err(|e| e.to_string())?;
        let n = f.read(&mut head).unwrap_or(0);
        if n == 4 && head == [0xD0, 0xCF, 0x11, 0xE0] {
            return Err(tr!("パスワード付きのファイル、または古い形式のファイルのため調べられません。パスワードを外して保存し直すと調べられます", "This file is password-protected or in an old format, so it cannot be checked. Remove the password and save it again to check it.").into());
        }
        Ok(())
    })() {
        rep.error = Some(e);
        return rep;
    }
    match File::open(path).map_err(|e| e.to_string()).and_then(|f| {
        let mut pkg = Pkg::open(std::io::BufReader::new(f))?;
        inspect(&mut pkg)
    }) {
        Ok((kind, findings, _)) => {
            rep.kind = kind.id();
            rep.kind_label = kind.label();
            rep.findings = findings;
        }
        Err(e) => rep.error = Some(e),
    }
    rep
}

pub fn inspect<R: Read + std::io::Seek>(
    pkg: &mut Pkg<R>,
) -> Result<(Kind, Vec<Finding>, Located), String> {
    let kind = kind_of(&pkg.names).ok_or(tr!(
        "表計算・プレゼン・文書のどのファイルでもありませんでした",
        "This is not a spreadsheet, presentation or document file."
    ))?;
    let mut out = Vec::new();
    let mut loc = Located::default();

    // --- 文書のプロパティ
    let root = pkg.rels("")?;
    for r in &root {
        let p = resolve("", &r.target);
        if r.is("/core-properties") {
            loc.core = Some(p);
        } else if r.is("/extended-properties") {
            loc.app = Some(p);
        } else if r.is("/custom-properties") {
            loc.custom = Some(p);
        } else if r.is("/thumbnail") {
            loc.thumbnail = Some(p);
        }
    }
    if loc.core.is_none() && pkg.has("docProps/core.xml") {
        loc.core = Some("docProps/core.xml".into());
    }
    if loc.app.is_none() && pkg.has("docProps/app.xml") {
        loc.app = Some("docProps/app.xml".into());
    }

    let mut personal = Vec::new();
    let mut other = Vec::new();
    if let Some(p) = loc.core.clone() {
        if let Some(x) = pkg.read(&p)? {
            for (name, value) in xml::element_texts(&x, &[CORE_PERSONAL, CORE_OTHER].concat())? {
                let value = value.trim();
                if value.is_empty() {
                    continue;
                }
                let line = format!("{}: {}", prop_label(&name), short(value, 80));
                if CORE_PERSONAL.contains(&name.as_str()) {
                    personal.push(line);
                } else {
                    other.push(line);
                }
            }
        }
    }
    if let Some(p) = loc.app.clone() {
        if let Some(x) = pkg.read(&p)? {
            for (name, value) in xml::element_texts(&x, APP_PERSONAL)? {
                if !value.trim().is_empty() {
                    personal.push(format!(
                        "{}: {}",
                        prop_label(&name),
                        short(value.trim(), 80)
                    ));
                }
            }
        }
    }
    if !personal.is_empty() {
        out.push(Finding {
            id: "props-personal",
            level: "personal",
            title: tr!("作成者などの名前", "Author and other names").into(),
            detail: tr!("ファイルの「プロパティ」に、作った人・最後に保存した人・会社名が記録されています。受け取った人もエクスプローラーのプロパティで見られます。", "The file's properties record who created it, who last saved it, and the company name. Anyone who receives the file can see them in File Explorer.").into(),
            items: personal,
            more: 0,
            removable: true,
            default_on: true,
            how_to: None,
        });
    }
    if !other.is_empty() {
        out.push(Finding {
            id: "props-other",
            level: "info",
            title: tr!("タイトル・キーワードなどのプロパティ", "Title, keywords and other properties").into(),
            detail: tr!("タイトル、件名、キーワード、コメント、最後に印刷した日時などが記録されています。社内向けのメモが入っていないか確かめてください。", "The title, subject, keywords, comments, last printed date and more are recorded. Check that no internal notes are included.").into(),
            items: other,
            more: 0,
            removable: true,
            default_on: false,
            how_to: None,
        });
    }
    if let Some(p) = loc.custom.clone() {
        if let Some(x) = pkg.read(&p)? {
            let mut items = Vec::new();
            let mut name = String::new();
            let mut depth_prop = false;
            let mut value = String::new();
            xml::walk(&x, |n| match n {
                xml::Node::Open { local, attrs, .. } if local == "property" => {
                    name = attr(&attrs, "name").unwrap_or("").to_string();
                    value.clear();
                    depth_prop = true;
                }
                xml::Node::Close { local } if local == "property" => {
                    items.push(format!("{}: {}", short(&name, 40), short(value.trim(), 60)));
                    depth_prop = false;
                }
                xml::Node::Text(t) if depth_prop => value.push_str(&t),
                _ => {}
            })?;
            let (items, more) = limited(items);
            out.push(Finding {
                id: "custom-props",
                level: "personal",
                title: tr!("ユーザー設定のプロパティ", "Custom properties").into(),
                detail: tr!("社内システムや文書管理ツールが書き込んだ情報（部署名・管理番号・分類など）が残っていることがあります。", "Information written by internal systems or document management tools (department, reference numbers, classification and so on) may remain.").into(),
                items,
                more,
                removable: true,
                default_on: true,
                how_to: None,
            });
        }
    }
    if let Some(p) = loc.thumbnail.clone() {
        if pkg.has(&p) {
            out.push(Finding {
                id: "thumbnail",
                level: "info",
                title: tr!("保存時の縮小画像", "Saved thumbnail").into(),
                detail: tr!("保存したときの 1 ページ目（1 枚目）の縮小画像が入っています。中身を書き換えたあとも古い画像のまま残ることがあります。", "A thumbnail of the first page or slide, made when the file was saved, is included. It may still show old content after you edit the file.").into(),
                items: vec![p.rsplit('/').next().unwrap_or(&p).to_string()],
                more: 0,
                removable: true,
                default_on: true,
                how_to: None,
            });
        }
    }

    match kind {
        Kind::Sheet => inspect_sheet(pkg, &mut out, &mut loc)?,
        Kind::Slides => inspect_slides(pkg, &mut out, &mut loc)?,
        Kind::Doc => inspect_doc(pkg, &mut out, &mut loc)?,
    }

    // --- 外部へのリンク・参照
    let rels_files = pkg.matching(|n| n.ends_with(".rels"));
    let mut ext = BTreeSet::new();
    for rf in &rels_files {
        let Some(x) = pkg.read(rf)? else { continue };
        for a in xml::elements(&x, "Relationship")? {
            if attr(&a, "TargetMode").is_some_and(|m| m.eq_ignore_ascii_case("External")) {
                let t = attr(&a, "Target").unwrap_or("").trim();
                if !t.is_empty() {
                    ext.insert(short(t, 120));
                }
            }
        }
    }
    if !ext.is_empty() {
        let has_local = ext.iter().any(|t| looks_local(t));
        let (items, more) = limited(ext.into_iter().collect());
        out.push(Finding {
            id: "external",
            level: if has_local { "personal" } else { "info" },
            title: tr!("外部へのリンク・参照", "External links and references").into(),
            detail: if has_local {
                tr!("ほかのファイルやフォルダの場所（パソコンのユーザー名や社内サーバー名が入ることがあります）への参照があります。リンク先が相手に必要か確かめてください。", "There are references to other files or folders (their paths may include your PC user name or internal server names). Check whether the recipient needs these links.")
            } else {
                tr!("Web ページなど外部へのリンクがあります。社内向けの URL が混ざっていないか確かめてください。", "There are links to web pages or other external locations. Check that no internal URLs are included.")
            }
            .into(),
            items,
            more,
            removable: false,
            default_on: false,
            how_to: Some(match kind {
                Kind::Sheet => tr!("ほかのファイルを参照している場合は、「データ」の「リンクの編集」でリンクを解除すると値だけが残ります。", "If it refers to other files, use \"Edit Links\" on the \"Data\" tab and break the links so that only the values remain.").into(),
                _ => tr!("リンクを右クリックして「リンクの削除」で外せます。", "Right-click the link and choose \"Remove Link\".").into(),
            }),
        });
    }

    // --- 埋め込まれたファイル・マクロ
    let emb = pkg.matching(|n| n.contains("/embeddings/"));
    if !emb.is_empty() {
        let (items, more) = limited(
            emb.iter()
                .map(|n| n.rsplit('/').next().unwrap_or(n).to_string())
                .collect(),
        );
        out.push(Finding {
            id: "embedded",
            level: "hidden",
            title: tr!("埋め込まれたファイル", "Embedded files").into(),
            detail: tr!("別のファイル（表やグラフの元データなど）が丸ごと埋め込まれています。グラフの元データには、見えていない数字が残っていることがあります。", "Other files (such as the source data of tables or charts) are embedded in full. Chart source data may contain numbers that are not visible.").into(),
            items,
            more,
            removable: false,
            default_on: false,
            how_to: Some(tr!("不要なら、埋め込まれた表やグラフを「図として貼り付け」で画像に置き換えると、元データは渡りません。", "If you do not need them, replace embedded tables or charts with pictures (\"Paste as Picture\") so the source data is not passed on.").into()),
        });
    }
    if pkg
        .names
        .iter()
        .any(|n| n.to_ascii_lowercase().ends_with("vbaproject.bin"))
    {
        out.push(Finding {
            id: "macros",
            level: "info",
            title: tr!("マクロ", "Macros").into(),
            detail: tr!("マクロ（プログラム）が入っています。受け取った人の環境では、警告が出たり開けなかったりすることがあります。", "The file contains macros (programs). Recipients may see warnings or be unable to open it.").into(),
            items: Vec::new(),
            more: 0,
            removable: false,
            default_on: false,
            how_to: Some(tr!("マクロが不要なら、マクロなしの形式（.xlsx / .pptx / .docx）で保存し直してください。", "If you do not need the macros, save the file again in a macro-free format (.xlsx / .pptx / .docx).").into()),
        });
    }

    Ok((kind, out, loc))
}

const CORE_PERSONAL: &[&str] = &["creator", "lastModifiedBy"];
const CORE_OTHER: &[&str] = &[
    "title",
    "subject",
    "keywords",
    "description",
    "category",
    "contentStatus",
    "lastPrinted",
];
const APP_PERSONAL: &[&str] = &["Company", "Manager"];

fn prop_label(name: &str) -> &str {
    match name {
        "creator" => tr!("作成者", "Author"),
        "lastModifiedBy" => tr!("最終更新者", "Last modified by"),
        "Company" => tr!("会社", "Company"),
        "Manager" => tr!("管理者", "Manager"),
        "title" => tr!("タイトル", "Title"),
        "subject" => tr!("件名", "Subject"),
        "keywords" => tr!("キーワード", "Keywords"),
        "description" => tr!("コメント", "Comments"),
        "category" => tr!("分類", "Category"),
        "contentStatus" => tr!("状態", "Status"),
        "lastPrinted" => tr!("最後に印刷した日時", "Last printed"),
        other => other,
    }
}

fn looks_local(t: &str) -> bool {
    let l = t.to_ascii_lowercase();
    l.starts_with("file:")
        || l.starts_with("\\\\")
        || l.contains(":\\")
        || (l.len() > 2 && l.as_bytes()[1] == b':')
        || l.contains("/users/")
        || !l.contains("://")
}

fn inspect_sheet<R: Read + std::io::Seek>(
    pkg: &mut Pkg<R>,
    out: &mut Vec<Finding>,
    loc: &mut Located,
) -> Result<(), String> {
    let wb = "xl/workbook.xml".to_string();
    loc.workbook = Some(wb.clone());
    let x = pkg.read(&wb)?.unwrap_or_default();
    // 保存した場所（パソコンのフォルダ）
    let abs: Vec<String> = xml::elements(&x, "absPath")?
        .iter()
        .filter_map(|a| attr(a, "url").map(str::to_string))
        .filter(|u| !u.is_empty())
        .collect();
    if !abs.is_empty() {
        out.push(Finding {
            id: "abs-path",
            level: "personal",
            title: tr!("保存したフォルダの場所", "Saved folder location").into(),
            detail: tr!("最後に保存したパソコンのフォルダの場所が記録されています。ユーザー名や社内サーバー名が含まれることがあります。", "The folder on the PC where the file was last saved is recorded. It may include your user name or internal server names.").into(),
            items: abs,
            more: 0,
            removable: true,
            default_on: true,
            how_to: None,
        });
    }
    // 非表示のシート
    let rels: HashMap<String, String> = pkg
        .rels(&wb)?
        .into_iter()
        .filter(|r| !r.external)
        .map(|r| (r.id, resolve(&wb, &r.target)))
        .collect();
    let mut hidden = Vec::new();
    let mut rows_cols = Vec::new();
    for a in xml::elements(&x, "sheet")? {
        let name = attr(&a, "name").unwrap_or("").to_string();
        match attr(&a, "state") {
            Some("hidden") => hidden.push(trf!("「{}」", "\"{}\"", short(&name, 40))),
            Some("veryHidden") => hidden.push(trf!(
                "「{}」（通常の操作では再表示できない設定）",
                "\"{}\" (set so that it cannot be unhidden normally)",
                short(&name, 40)
            )),
            _ => {}
        }
        let Some(part) = attr(&a, "id").and_then(|id| rels.get(id)) else {
            continue;
        };
        let Some(sx) = pkg.read(part)? else { continue };
        let (mut rows, mut cols) = (0usize, 0usize);
        xml::walk(&sx, |n| {
            if let xml::Node::Open { local, attrs, .. } = n {
                let h = attr(&attrs, "hidden").is_some_and(|v| v == "1" || v == "true");
                if h && local == "row" {
                    rows += 1;
                } else if h && local == "col" {
                    let span = attr(&attrs, "min")
                        .zip(attr(&attrs, "max"))
                        .and_then(|(a, b)| {
                            Some(
                                b.parse::<usize>()
                                    .ok()?
                                    .saturating_sub(a.parse::<usize>().ok()?)
                                    + 1,
                            )
                        });
                    cols += span.unwrap_or(1).min(16384);
                }
            }
        })?;
        if rows + cols > 0 {
            let mut s = trf!("「{}」: ", "\"{}\": ", short(&name, 40));
            if rows > 0 {
                s += &trf!("非表示の行 {rows}", "hidden rows: {rows}");
            }
            if cols > 0 {
                s += &trf!(
                    "{}非表示の列 {cols}",
                    "{}hidden columns: {cols}",
                    if rows > 0 { tr!("、", ", ") } else { "" }
                );
            }
            rows_cols.push(s);
        }
    }
    if !hidden.is_empty() {
        let (items, more) = limited(hidden);
        out.push(Finding {
            id: "hidden-sheets",
            level: "hidden",
            title: tr!("非表示のシート", "Hidden sheets").into(),
            detail: tr!("見えないようにしてあるシートがあります。受け取った人は再表示して中身を見られます。", "Some sheets are hidden. Recipients can unhide them and see their contents.").into(),
            items,
            more,
            removable: false,
            default_on: false,
            how_to: Some(tr!("シート見出しを右クリックして「再表示」で中身を確かめ、不要ならシートごと削除してください。", "Right-click a sheet tab and choose \"Unhide\" to check the contents, then delete the sheet if it is not needed.").into()),
        });
    }
    if !rows_cols.is_empty() {
        let (items, more) = limited(rows_cols);
        out.push(Finding {
            id: "hidden-rows",
            level: "hidden",
            title: tr!("非表示の行・列", "Hidden rows and columns").into(),
            detail: tr!("隠してある行や列があります。隠しただけでは中身は残っていて、受け取った人は再表示できます。", "Some rows or columns are hidden. Hiding does not remove the contents, and recipients can unhide them.").into(),
            items,
            more,
            removable: false,
            default_on: false,
            how_to: Some(tr!("シート全体を選んで右クリック →「再表示」で中身を確かめ、不要なら行・列ごと削除してください。", "Select the whole sheet, right-click and choose \"Unhide\" to check the contents, then delete the rows or columns if they are not needed.").into()),
        });
    }
    // コメント・メモ
    let comment_parts = pkg.matching(|n| {
        let l = n.to_ascii_lowercase();
        (l.starts_with("xl/comments") && l.ends_with(".xml"))
            || l.starts_with("xl/threadedcomments/")
    });
    let mut count = 0usize;
    let mut authors = BTreeSet::new();
    for p in &comment_parts {
        let Some(cx) = pkg.read(p)? else { continue };
        if p.to_ascii_lowercase().starts_with("xl/threadedcomments/") {
            count += xml::elements(&cx, "threadedComment")?.len();
        } else {
            count += xml::elements(&cx, "comment")?.len();
            for (_, a) in xml::element_texts(&cx, &["author"])? {
                if !a.trim().is_empty() && !a.starts_with("tc=") {
                    authors.insert(short(a.trim(), 40));
                }
            }
        }
    }
    for p in pkg.matching(|n| n.to_ascii_lowercase().starts_with("xl/persons/")) {
        if let Some(px) = pkg.read(&p)? {
            for a in xml::elements(&px, "person")? {
                if let Some(n) = attr(&a, "displayName").filter(|n| !n.trim().is_empty()) {
                    authors.insert(short(n.trim(), 40));
                }
            }
        }
    }
    if count > 0 {
        push_comments(out, count, authors, tr!("セルを右クリックして「コメントの削除」（または「メモの削除」）で消せます。「校閲」タブからまとめて消すこともできます。", "Right-click a cell and choose \"Delete Comment\" (or \"Delete Note\"). You can also delete them all from the \"Review\" tab."));
    }
    Ok(())
}

fn push_comments(out: &mut Vec<Finding>, count: usize, authors: BTreeSet<String>, how: &str) {
    let unit = match (i18n::is_en(), count) {
        (false, _) => " 件",
        (true, 1) => " comment",
        (true, _) => " comments",
    };
    let mut items = vec![format!("{count}{unit}")];
    if !authors.is_empty() {
        items.push(trf!(
            "書いた人: {}",
            "Written by: {}",
            authors
                .into_iter()
                .collect::<Vec<_>>()
                .join(tr!("、", ", "))
        ));
    }
    out.push(Finding {
        id: "comments",
        level: "personal",
        title: tr!("コメント・メモ", "Comments and notes").into(),
        detail: tr!("やり取りのコメントやメモが残っています。書いた人の名前も一緒に記録されています。", "Comments and notes from discussions remain, along with the names of the people who wrote them.")
            .into(),
        items,
        more: 0,
        removable: false,
        default_on: false,
        how_to: Some(how.into()),
    });
}

fn inspect_slides<R: Read + std::io::Seek>(
    pkg: &mut Pkg<R>,
    out: &mut Vec<Finding>,
    loc: &mut Located,
) -> Result<(), String> {
    let pres = "ppt/presentation.xml";
    let px = pkg.read(pres)?.unwrap_or_default();
    let rels: HashMap<String, String> = pkg
        .rels(pres)?
        .into_iter()
        .filter(|r| !r.external)
        .map(|r| (r.id, resolve(pres, &r.target)))
        .collect();
    // sldId には数字の id と、関係を指す r:id の 2 つの "id" がある。関係の Id として引けるほうを使う
    let order: Vec<String> = xml::elements(&px, "sldId")?
        .iter()
        .filter_map(|a| {
            a.iter()
                .filter(|(k, _)| k == "id")
                .find_map(|(_, v)| rels.get(v))
                .cloned()
        })
        .collect();
    let mut hidden = Vec::new();
    let mut notes = Vec::new();
    let mut seen_notes = BTreeSet::new();
    for (i, slide) in order.iter().enumerate() {
        let no = i + 1;
        if let Some(sx) = pkg.read(slide)? {
            let mut first = true;
            let mut is_hidden = false;
            xml::walk(&sx, |n| {
                if let xml::Node::Open { attrs, .. } = n {
                    if first {
                        is_hidden = attr(&attrs, "show").is_some_and(|v| v == "0" || v == "false");
                        first = false;
                    }
                }
            })?;
            if is_hidden {
                hidden.push(trf!("スライド {no}", "Slide {no}"));
            }
        }
        for r in pkg.rels(slide)? {
            if r.is("/notesSlide") && !r.external {
                let np = resolve(slide, &r.target);
                if let Some(nx) = pkg.read(&np)? {
                    let text = notes_text(&nx)?;
                    if !text.is_empty() {
                        notes.push(trf!(
                            "スライド {no}: {}",
                            "Slide {no}: {}",
                            short(&text, 60)
                        ));
                    }
                    seen_notes.insert(np);
                }
            }
        }
    }
    // スライドから辿れないノートも消す対象にする
    for np in pkg.matching(|n| n.starts_with("ppt/notesSlides/") && n.ends_with(".xml")) {
        if !seen_notes.contains(&np) {
            if let Some(nx) = pkg.read(&np)? {
                if !notes_text(&nx)?.is_empty() {
                    notes.push(trf!(
                        "（どのスライドか分からないノート）{}",
                        "(note not linked to a slide) {}",
                        np.rsplit('/').next().unwrap_or("")
                    ));
                }
            }
            seen_notes.insert(np);
        }
    }
    loc.notes = seen_notes.into_iter().collect();
    if !notes.is_empty() {
        let (items, more) = limited(notes);
        out.push(Finding {
            id: "notes",
            level: "hidden",
            title: tr!("発表者ノート", "Speaker notes").into(),
            detail: tr!("スライドの下に書いたノート（台本・メモ）が残っています。ファイルを渡すと相手も読めます。消すと、すべてのスライドのノートの文字が空になります。", "Notes written below the slides (scripts, memos) remain. Recipients can read them. Removing them clears the note text on every slide.").into(),
            items,
            more,
            removable: true,
            default_on: false,
            how_to: None,
        });
    }
    if !hidden.is_empty() {
        let (items, more) = limited(hidden);
        out.push(Finding {
            id: "hidden-slides",
            level: "hidden",
            title: tr!("非表示のスライド", "Hidden slides").into(),
            detail:
                tr!("スライドショーでは飛ばされるスライドがあります。ファイルを開けば中身は見られます。", "Some slides are skipped in the slide show. Anyone who opens the file can still see them.")
                    .into(),
            items,
            more,
            removable: false,
            default_on: false,
            how_to: Some(
                tr!("スライド一覧で薄く表示されているスライドを確かめ、不要なら削除してください。", "Check the slides shown faded in the slide list, and delete them if they are not needed.")
                    .into(),
            ),
        });
    }
    // コメント
    let mut count = 0usize;
    for p in pkg.matching(|n| n.starts_with("ppt/comments/") && n.ends_with(".xml")) {
        if let Some(cx) = pkg.read(&p)? {
            count += xml::elements(&cx, "cm")?.len();
        }
    }
    let mut authors = BTreeSet::new();
    for p in ["ppt/commentAuthors.xml", "ppt/authors.xml"] {
        if let Some(ax) = pkg.read(p)? {
            for tag in ["cmAuthor", "author"] {
                for a in xml::elements(&ax, tag)? {
                    if let Some(n) = attr(&a, "name").filter(|n| !n.trim().is_empty()) {
                        authors.insert(short(n.trim(), 40));
                    }
                }
            }
        }
    }
    if count > 0 {
        push_comments(
            out,
            count,
            authors,
            tr!("「校閲」タブの「削除」から、スライド内のコメントをまとめて消せます。", "Use \"Delete\" on the \"Review\" tab to delete all comments in the presentation at once."),
        );
    }
    Ok(())
}

/// ノートの文字（スライド番号などの自動の文字は除く）
fn notes_text(x: &str) -> Result<String, String> {
    let mut text = String::new();
    let mut in_fld = 0usize;
    let mut in_t = false;
    xml::walk(x, |n| match n {
        xml::Node::Open { local, empty, .. } => {
            if local == "fld" && !empty {
                in_fld += 1;
            } else if local == "t" && in_fld == 0 && !empty {
                in_t = true;
            } else if local == "p" && !text.is_empty() && !text.ends_with(' ') {
                text.push(' ');
            }
        }
        xml::Node::Close { local } => {
            if local == "fld" && in_fld > 0 {
                in_fld -= 1;
            } else if local == "t" {
                in_t = false;
            }
        }
        xml::Node::Text(t) if in_t => text.push_str(&t),
        _ => {}
    })?;
    Ok(text.trim().to_string())
}

fn inspect_doc<R: Read + std::io::Seek>(
    pkg: &mut Pkg<R>,
    out: &mut Vec<Finding>,
    loc: &mut Located,
) -> Result<(), String> {
    let doc = "word/document.xml";
    let dx = pkg.read(doc)?.unwrap_or_default();
    let (mut ins, mut del, mut vanish) = (0usize, 0usize, 0usize);
    let mut authors = BTreeSet::new();
    xml::walk(&dx, |n| {
        if let xml::Node::Open { local, attrs, .. } = n {
            match local.as_str() {
                "ins" | "del" => {
                    if local == "ins" {
                        ins += 1;
                    } else {
                        del += 1;
                    }
                    if let Some(a) = attr(&attrs, "author").filter(|a| !a.trim().is_empty()) {
                        authors.insert(short(a.trim(), 40));
                    }
                }
                "vanish" if attr(&attrs, "val").is_none_or(|v| v != "0" && v != "false") => {
                    vanish += 1
                }
                _ => {}
            }
        }
    })?;
    if ins + del > 0 {
        let mut items = vec![trf!(
            "挿入 {ins} か所・削除 {del} か所",
            "{ins} insertions, {del} deletions"
        )];
        if !authors.is_empty() {
            items.push(trf!(
                "変更した人: {}",
                "Changed by: {}",
                authors
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(tr!("、", ", "))
            ));
        }
        out.push(Finding {
            id: "revisions",
            level: "personal",
            title: tr!("変更履歴", "Tracked changes").into(),
            detail: tr!("変更履歴が残っています。消したはずの文章や、変更した人の名前を相手が見られます。", "Tracked changes remain. Recipients can see text you deleted and the names of the people who made the changes.").into(),
            items,
            more: 0,
            removable: false,
            default_on: false,
            how_to: Some(tr!("「校閲」タブで「すべての変更を承諾」（または「元に戻す」）を選ぶと履歴が消えます。", "On the \"Review\" tab, choose \"Accept All Changes\" (or \"Reject All Changes\") to clear the history.").into()),
        });
    }
    if vanish > 0 {
        out.push(Finding {
            id: "hidden-text",
            level: "hidden",
            title: tr!("隠し文字", "Hidden text").into(),
            detail: tr!("「隠し文字」に設定された文章があります。画面や印刷には出ませんが、ファイルには残っています。", "Some text is formatted as hidden. It does not appear on screen or in print, but it remains in the file.").into(),
            items: vec![match (i18n::is_en(), vanish) {
                (false, _) => format!("{vanish} か所"),
                (true, 1) => "1 place".into(),
                (true, _) => format!("{vanish} places"),
            }],
            more: 0,
            removable: false,
            default_on: false,
            how_to: Some(tr!("「ホーム」タブの「編集記号の表示/非表示」を押すと、点線の下線付きで見えるようになります。", "Click \"Show/Hide\" (the paragraph mark) on the \"Home\" tab to see it with a dotted underline.").into()),
        });
    }
    let mut count = 0usize;
    let mut cauthors = BTreeSet::new();
    if let Some(cx) = pkg.read("word/comments.xml")? {
        for a in xml::elements(&cx, "comment")? {
            count += 1;
            if let Some(n) = attr(&a, "author").filter(|n| !n.trim().is_empty()) {
                cauthors.insert(short(n.trim(), 40));
            }
        }
    }
    if count > 0 {
        push_comments(
            out,
            count,
            cauthors,
            tr!("「校閲」タブの「削除」→「ドキュメント内のすべてのコメントを削除」で消せます。", "On the \"Review\" tab, choose \"Delete\" and then \"Delete All Comments in Document\"."),
        );
    }
    // 文書のひな形（テンプレート）の場所
    let settings = "word/settings.xml";
    let tmpl: Vec<String> = pkg
        .rels(settings)?
        .into_iter()
        .filter(|r| r.is("/attachedTemplate"))
        .map(|r| r.target)
        .filter(|t| !t.is_empty())
        .collect();
    if !tmpl.is_empty() {
        loc.settings = Some(settings.into());
        out.push(Finding {
            id: "template-path",
            level: "personal",
            title: tr!("ひな形（テンプレート）の場所", "Template location").into(),
            detail: tr!("作るときに使ったひな形ファイルの場所が記録されています。パソコンのユーザー名や社内サーバー名が含まれることがあります。", "The location of the template used to create the document is recorded. It may include your PC user name or internal server names.").into(),
            items: tmpl,
            more: 0,
            removable: true,
            default_on: true,
            how_to: None,
        });
    }
    Ok(())
}

// ---------------------------------------------------------------- 消したコピーを作る

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CleanResult {
    pub output: String,
    pub removed: Vec<String>,
    pub after: Report,
}

pub const REMOVABLE: &[&str] = &[
    "props-personal",
    "props-other",
    "custom-props",
    "thumbnail",
    "abs-path",
    "notes",
    "template-path",
];

/// 元のファイルの隣に「（元の名前）_共有用.xlsx」を作る。同じ名前があれば (2), (3)… を付ける
pub fn output_path(input: &Path) -> PathBuf {
    let dir = input.parent().unwrap_or(Path::new("."));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let ext = input
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    // 日本語の画面では「_共有用」、英語の画面では「_share」
    let suffix = tr!("_共有用", "_share");
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{stem}{suffix}.{ext}")
        } else {
            format!("{stem}{suffix} ({n}).{ext}")
        };
        let p = dir.join(name);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}{suffix}_{}.{ext}", std::process::id()))
}

type Edit<'a> = &'a dyn Fn(&str) -> Result<String, String>;

/// 部品の中身を書き換える（同じ部品を何度書き換えても、前の書き換えに重ねる）
fn edit_part<R: Read + std::io::Seek>(
    pkg: &mut Pkg<R>,
    edits: &mut HashMap<String, String>,
    part: &str,
    f: Edit,
) -> Result<(), String> {
    let cur = match edits.get(part) {
        Some(s) => s.clone(),
        None => match pkg.read(part)? {
            Some(s) => s,
            None => return Ok(()),
        },
    };
    edits.insert(part.to_string(), f(&cur)?);
    Ok(())
}

/// 部品を取り除き、それを指す関係と種類の登録も消す
fn drop_part<R: Read + std::io::Seek>(
    pkg: &mut Pkg<R>,
    edits: &mut HashMap<String, String>,
    drop_parts: &mut BTreeSet<String>,
    part: &str,
    owner: &str,
) -> Result<(), String> {
    drop_parts.insert(part.to_string());
    let rp = rels_path(owner);
    edit_part(pkg, edits, &rp, &|x| {
        xml::remove_elements(x, |l, a| {
            l == "Relationship" && attr(a, "Target").is_some_and(|t| resolve(owner, t) == part)
        })
    })?;
    let pn = format!("/{part}");
    edit_part(pkg, edits, "[Content_Types].xml", &|x| {
        xml::remove_elements(x, |l, a| {
            l == "Override" && attr(a, "PartName").is_some_and(|p| p.eq_ignore_ascii_case(&pn))
        })
    })?;
    Ok(())
}

/// 選んだ項目を消した中身を、`writer` に ZIP として書く
pub fn clean_to<R: Read + std::io::Seek, W: Write + std::io::Seek>(
    pkg: &mut Pkg<R>,
    remove: &[String],
    writer: W,
) -> Result<Vec<String>, String> {
    let (_, findings, loc) = inspect(pkg)?;
    let want = |id: &str| {
        remove.iter().any(|r| r == id) && findings.iter().any(|f| f.id == id && f.removable)
    };
    let mut drop_parts: BTreeSet<String> = BTreeSet::new();
    let mut edits: HashMap<String, String> = HashMap::new();
    let mut done = Vec::new();

    if want("props-personal") {
        if let Some(p) = &loc.core {
            edit_part(pkg, &mut edits, p, &|x| {
                xml::remove_elements(x, |l, _| CORE_PERSONAL.contains(&l))
            })?;
        }
        if let Some(p) = &loc.app {
            edit_part(pkg, &mut edits, p, &|x| {
                xml::remove_elements(x, |l, _| APP_PERSONAL.contains(&l))
            })?;
        }
        done.push("props-personal".into());
    }
    if want("props-other") {
        if let Some(p) = &loc.core {
            edit_part(pkg, &mut edits, p, &|x| {
                xml::remove_elements(x, |l, _| CORE_OTHER.contains(&l))
            })?;
        }
        done.push("props-other".into());
    }
    if want("custom-props") {
        if let Some(p) = &loc.custom {
            drop_part(pkg, &mut edits, &mut drop_parts, p, "")?;
        }
        done.push("custom-props".into());
    }
    if want("thumbnail") {
        if let Some(p) = &loc.thumbnail {
            drop_part(pkg, &mut edits, &mut drop_parts, p, "")?;
        }
        done.push("thumbnail".into());
    }
    if want("abs-path") {
        if let Some(p) = &loc.workbook {
            edit_part(pkg, &mut edits, p, &|x| {
                xml::remove_containing(x, "AlternateContent", "absPath")
            })?;
        }
        done.push("abs-path".into());
    }
    if want("notes") {
        for p in &loc.notes {
            edit_part(pkg, &mut edits, p, &|x| xml::clear_texts(x, "t", "fld"))?;
        }
        done.push("notes".into());
    }
    if want("template-path") {
        if let Some(p) = &loc.settings {
            edit_part(pkg, &mut edits, p, &|x| {
                xml::remove_elements(x, |l, _| l == "attachedTemplate")
            })?;
            edit_part(pkg, &mut edits, &rels_path(p), &|x| {
                xml::remove_elements(x, |l, a| {
                    l == "Relationship"
                        && attr(a, "Type").is_some_and(|t| t.ends_with("/attachedTemplate"))
                })
            })?;
        }
        done.push("template-path".into());
    }

    let mut w = ZipWriter::new(writer);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for i in 0..pkg.zip.len() {
        let name = pkg
            .zip
            .name_for_index(i)
            .and_then(|r| r.ok())
            .map(|c| c.into_owned())
            .unwrap_or_default();
        if drop_parts.contains(&name) {
            continue;
        }
        if let Some(body) = edits.get(&name) {
            w.start_file(name.as_str(), opts).map_err(|e| {
                trf!(
                    "書き出しに失敗しました（{e}）",
                    "Failed to write the copy ({e})"
                )
            })?;
            w.write_all(body.as_bytes()).map_err(|e| {
                trf!(
                    "書き出しに失敗しました（{e}）",
                    "Failed to write the copy ({e})"
                )
            })?;
        } else {
            let f = pkg.zip.by_index_raw(i).map_err(|e| {
                trf!(
                    "「{name}」を写せませんでした（{e}）",
                    "Could not copy \"{name}\" ({e})"
                )
            })?;
            w.raw_copy_file(f).map_err(|e| {
                trf!(
                    "「{name}」を写せませんでした（{e}）",
                    "Could not copy \"{name}\" ({e})"
                )
            })?;
        }
    }
    w.finish().map_err(|e| {
        trf!(
            "書き出しに失敗しました（{e}）",
            "Failed to write the copy ({e})"
        )
    })?;
    Ok(done)
}

pub fn clean_path(input: &Path, remove: &[String]) -> Result<CleanResult, String> {
    let ext = input
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !EXTENSIONS.contains(&ext.as_str()) {
        return Err(tr!(
            "対応していない種類のファイルです",
            "This file type is not supported"
        )
        .into());
    }
    if remove.iter().any(|r| !REMOVABLE.contains(&r.as_str())) {
        return Err(tr!(
            "消せない項目が指定されました",
            "An item that cannot be removed was specified"
        )
        .into());
    }
    let out = output_path(input);
    let dir = out.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(
        ".~share-check-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let result = (|| -> Result<Vec<String>, String> {
        let src = File::open(input).map_err(|e| {
            trf!(
                "ファイルを開けませんでした（{e}）",
                "Could not open the file ({e})"
            )
        })?;
        let mut pkg = Pkg::open(std::io::BufReader::new(src))?;
        let dst = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| trf!("同じフォルダにファイルを作れませんでした（{e}）。書き込みできるフォルダにコピーしてから試してください", "Could not create a file in the same folder ({e}). Copy the file to a folder you can write to and try again."))?;
        let done = clean_to(&mut pkg, remove, std::io::BufWriter::new(dst))?;
        Ok(done)
    })();
    let done = match result {
        Ok(d) => d,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    // 書いたものを読み直して、消したはずの項目が残っていないか確かめる
    let check = (|| -> Result<Vec<Finding>, String> {
        let f = File::open(&tmp).map_err(|e| e.to_string())?;
        let mut pkg = Pkg::open(std::io::BufReader::new(f))?;
        Ok(inspect(&mut pkg)?.1)
    })();
    match check {
        Ok(findings) if !findings.iter().any(|f| done.iter().any(|d| d == f.id)) => {}
        Ok(_) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(tr!(
                "消したはずの項目が残っていたため、コピーを作るのをやめました",
                "Stopped: an item that should have been removed was still in the copy."
            )
            .into());
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(trf!(
                "作ったコピーを読み直せなかったため、やめました（{e}）",
                "Stopped: could not read the copy back ({e})"
            ));
        }
    }
    // 既にある名前には上書きしない（rename は相手があると失敗する）
    if out.exists() {
        let _ = std::fs::remove_file(&tmp);
        return Err(tr!(
            "同じ名前のファイルができていたため、やめました。もう一度試してください",
            "Stopped: a file with the same name appeared. Please try again."
        )
        .into());
    }
    if let Err(e) = std::fs::rename(&tmp, &out) {
        let _ = std::fs::remove_file(&tmp);
        return Err(trf!(
            "コピーを保存できませんでした（{e}）",
            "Could not save the copy ({e})"
        ));
    }
    let after = inspect_path(&out);
    Ok(CleanResult {
        output: out.to_string_lossy().into_owned(),
        removed: done,
        after,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Cursor;

    pub fn build(parts: &[(&str, &str)]) -> Vec<u8> {
        let mut w = ZipWriter::new(Cursor::new(Vec::new()));
        for (n, b) in parts {
            w.start_file(*n, SimpleFileOptions::default()).unwrap();
            w.write_all(b.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    const CT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Override PartName="/docProps/custom.xml" ContentType="application/vnd.openxmlformats-officedocument.custom-properties+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/><Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties" Target="docProps/custom.xml"/><Relationship Id="rId5" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail" Target="docProps/thumbnail.emf"/></Relationships>"#;
    const CORE: &str = r#"<?xml version="1.0" encoding="UTF-8"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>見積書</dc:title><dc:creator>山田 太郎</dc:creator><cp:lastModifiedBy>佐藤 花子</cp:lastModifiedBy></cp:coreProperties>"#;
    const APP: &str = r#"<?xml version="1.0"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>X</Application><Company>ハシト商事</Company></Properties>"#;
    const CUSTOM: &str = r#"<?xml version="1.0"?><Properties xmlns="c" xmlns:vt="v"><property fmtid="{D5CDD505}" pid="2" name="部署"><vt:lpwstr>営業二課</vt:lpwstr></property></Properties>"#;

    pub fn sample_sheet() -> Vec<u8> {
        build(&[
            ("[Content_Types].xml", CT),
            ("_rels/.rels", ROOT_RELS),
            ("docProps/core.xml", CORE),
            ("docProps/app.xml", APP),
            ("docProps/custom.xml", CUSTOM),
            ("docProps/thumbnail.emf", "EMF"),
            (
                "xl/workbook.xml",
                r#"<workbook xmlns="m" xmlns:r="r" xmlns:mc="mc" xmlns:x15ac="a"><mc:AlternateContent><mc:Choice Requires="x15"><x15ac:absPath url="C:\Users\taro\Documents\"/></mc:Choice></mc:AlternateContent><sheets><sheet name="一覧" sheetId="1" r:id="rId1"/><sheet name="原価" sheetId="2" state="hidden" r:id="rId2"/></sheets></workbook>"#,
            ),
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationships><Relationship Id="rId1" Type="t/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="t/worksheet" Target="/xl/worksheets/sheet2.xml"/></Relationships>"#,
            ),
            (
                "xl/worksheets/sheet1.xml",
                r#"<worksheet><cols><col min="2" max="4" hidden="1"/></cols><sheetData><row r="1"/><row r="2" hidden="1"/></sheetData></worksheet>"#,
            ),
            ("xl/worksheets/sheet2.xml", "<worksheet/>"),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                r#"<Relationships><Relationship Id="rId9" Type="t/externalLinkPath" Target="file:///C:\Users\taro\元データ.xlsx" TargetMode="External"/></Relationships>"#,
            ),
            (
                "xl/comments1.xml",
                r#"<comments><authors><author>山田 太郎</author></authors><commentList><comment ref="A1" authorId="0"/></commentList></comments>"#,
            ),
        ])
    }

    #[test]
    fn paths() {
        assert_eq!(rels_path("xl/workbook.xml"), "xl/_rels/workbook.xml.rels");
        assert_eq!(rels_path(""), "_rels/.rels");
        assert_eq!(
            resolve("xl/workbook.xml", "worksheets/sheet1.xml"),
            "xl/worksheets/sheet1.xml"
        );
        assert_eq!(
            resolve("ppt/slides/slide1.xml", "../notesSlides/notesSlide1.xml"),
            "ppt/notesSlides/notesSlide1.xml"
        );
        assert_eq!(resolve("xl/workbook.xml", "/xl/x.xml"), "xl/x.xml");
        assert_eq!(resolve("", "docProps/core.xml"), "docProps/core.xml");
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["s10.xml", "s9.xml", "s1.xml"];
        v.sort_by(|a, b| natural_key(a).cmp(&natural_key(b)));
        assert_eq!(v, ["s1.xml", "s9.xml", "s10.xml"]);
    }

    fn ids(f: &[Finding]) -> Vec<&'static str> {
        f.iter().map(|f| f.id).collect()
    }

    #[test]
    fn inspects_and_cleans_sheet() {
        let mut pkg = Pkg::open(Cursor::new(sample_sheet())).unwrap();
        let (kind, f, _) = inspect(&mut pkg).unwrap();
        assert_eq!(kind, Kind::Sheet);
        let got = ids(&f);
        for want in [
            "props-personal",
            "props-other",
            "custom-props",
            "thumbnail",
            "abs-path",
            "hidden-sheets",
            "hidden-rows",
            "comments",
            "external",
        ] {
            assert!(got.contains(&want), "{want} がない: {got:?}");
        }
        let p = f.iter().find(|f| f.id == "props-personal").unwrap();
        assert!(
            p.items.iter().any(|i| i.contains("山田 太郎"))
                && p.items.iter().any(|i| i.contains("ハシト商事"))
        );
        let hr = f.iter().find(|f| f.id == "hidden-rows").unwrap();
        assert_eq!(hr.items, ["「一覧」: 非表示の行 1、非表示の列 3"]);
        assert_eq!(
            f.iter().find(|f| f.id == "external").unwrap().level,
            "personal"
        );

        let remove: Vec<String> = ["props-personal", "custom-props", "thumbnail", "abs-path"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut out = Cursor::new(Vec::new());
        let done = clean_to(&mut pkg, &remove, &mut out).unwrap();
        assert_eq!(done.len(), 4);
        let mut after = Pkg::open(Cursor::new(out.into_inner())).unwrap();
        let (_, f2, _) = inspect(&mut after).unwrap();
        let got = ids(&f2);
        for gone in ["props-personal", "custom-props", "thumbnail", "abs-path"] {
            assert!(!got.contains(&gone), "{gone} が残った");
        }
        assert!(got.contains(&"props-other") && got.contains(&"hidden-sheets"));
        assert!(!after.has("docProps/custom.xml") && !after.has("docProps/thumbnail.emf"));
        let ct = after.read("[Content_Types].xml").unwrap().unwrap();
        assert!(!ct.contains("custom.xml") && ct.contains("core.xml"));
        let rels = after.read("_rels/.rels").unwrap().unwrap();
        assert!(
            !rels.contains("custom.xml")
                && !rels.contains("thumbnail")
                && rels.contains("core.xml")
        );
        let core = after.read("docProps/core.xml").unwrap().unwrap();
        assert!(!core.contains("山田") && !core.contains("佐藤") && core.contains("見積書"));
        let wb = after.read("xl/workbook.xml").unwrap().unwrap();
        assert!(!wb.contains("taro") && wb.contains("原価"));
        // 書き換えていない部品は同じ中身
        assert_eq!(
            after.read("xl/worksheets/sheet1.xml").unwrap().unwrap(),
            r#"<worksheet><cols><col min="2" max="4" hidden="1"/></cols><sheetData><row r="1"/><row r="2" hidden="1"/></sheetData></worksheet>"#
        );
    }

    #[test]
    fn slides_notes_and_hidden() {
        let data = build(&[
            ("[Content_Types].xml", "<Types/>"),
            (
                "_rels/.rels",
                r#"<Relationships><Relationship Id="r1" Type="x/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#,
            ),
            (
                "ppt/presentation.xml",
                r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="257" r:id="rId3"/><p:sldId id="256" r:id="rId2"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                r#"<Relationships><Relationship Id="rId2" Type="x/slide" Target="slides/slide1.xml"/><Relationship Id="rId3" Type="x/slide" Target="slides/slide2.xml"/></Relationships>"#,
            ),
            (
                "ppt/slides/slide1.xml",
                r#"<p:sld xmlns:p="p" show="0"><p:cSld/></p:sld>"#,
            ),
            (
                "ppt/slides/slide2.xml",
                r#"<p:sld xmlns:p="p"><p:cSld/></p:sld>"#,
            ),
            (
                "ppt/slides/_rels/slide1.xml.rels",
                r#"<Relationships><Relationship Id="rId1" Type="x/notesSlide" Target="../notesSlides/notesSlide1.xml"/></Relationships>"#,
            ),
            (
                "ppt/notesSlides/notesSlide1.xml",
                r#"<p:notes xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>値引きは 3 割まで</a:t></a:r></a:p><a:p><a:fld type="slidenum"><a:t>2</a:t></a:fld></a:p></p:notes>"#,
            ),
            (
                "ppt/comments/modernComment_100.xml",
                r#"<p188:cmLst xmlns:p188="x"><p188:cm id="1" authorId="a"/></p188:cmLst>"#,
            ),
            (
                "ppt/authors.xml",
                r#"<p188:authorLst xmlns:p188="x"><p188:author id="a" name="鈴木 一郎"/></p188:authorLst>"#,
            ),
        ]);
        let mut pkg = Pkg::open(Cursor::new(data)).unwrap();
        let (kind, f, _) = inspect(&mut pkg).unwrap();
        assert_eq!(kind, Kind::Slides);
        // slide1 は 2 枚目（sldIdLst の順）
        assert_eq!(
            f.iter().find(|f| f.id == "hidden-slides").unwrap().items,
            ["スライド 2"]
        );
        assert_eq!(
            f.iter().find(|f| f.id == "notes").unwrap().items,
            ["スライド 2: 値引きは 3 割まで"]
        );
        let c = f.iter().find(|f| f.id == "comments").unwrap();
        assert!(c.items[0] == "1 件" && c.items[1].contains("鈴木 一郎"));
        let mut out = Cursor::new(Vec::new());
        clean_to(&mut pkg, &["notes".to_string()], &mut out).unwrap();
        let mut after = Pkg::open(Cursor::new(out.into_inner())).unwrap();
        let n = after
            .read("ppt/notesSlides/notesSlide1.xml")
            .unwrap()
            .unwrap();
        assert!(!n.contains("値引き") && n.contains("<a:t>2</a:t>"));
        assert!(!ids(&inspect(&mut after).unwrap().1).contains(&"notes"));
    }

    #[test]
    fn doc_revisions_and_template() {
        let data = build(&[
            ("[Content_Types].xml", "<Types/>"),
            ("_rels/.rels", "<Relationships/>"),
            (
                "word/document.xml",
                r#"<w:document xmlns:w="w"><w:body><w:p><w:ins w:author="田中"><w:r><w:t>追加</w:t></w:r></w:ins><w:del w:author="田中"/><w:r><w:rPr><w:vanish/></w:rPr><w:t>秘</w:t></w:r></w:p></w:body></w:document>"#,
            ),
            (
                "word/settings.xml",
                r#"<w:settings xmlns:w="w" xmlns:r="r"><w:zoom w:percent="100"/><w:attachedTemplate r:id="rId1"/></w:settings>"#,
            ),
            (
                "word/_rels/settings.xml.rels",
                r#"<Relationships><Relationship Id="rId1" Type="http://x/attachedTemplate" Target="file:///C:\Users\tanaka\AppData\Roaming\Templates\Normal.dotm" TargetMode="External"/></Relationships>"#,
            ),
            (
                "word/comments.xml",
                r#"<w:comments xmlns:w="w"><w:comment w:id="0" w:author="田中"/></w:comments>"#,
            ),
        ]);
        let mut pkg = Pkg::open(Cursor::new(data)).unwrap();
        let (kind, f, _) = inspect(&mut pkg).unwrap();
        assert_eq!(kind, Kind::Doc);
        let got = ids(&f);
        for want in [
            "revisions",
            "hidden-text",
            "comments",
            "template-path",
            "external",
        ] {
            assert!(got.contains(&want), "{want} がない: {got:?}");
        }
        let mut out = Cursor::new(Vec::new());
        clean_to(&mut pkg, &["template-path".to_string()], &mut out).unwrap();
        let mut after = Pkg::open(Cursor::new(out.into_inner())).unwrap();
        let s = after.read("word/settings.xml").unwrap().unwrap();
        assert!(!s.contains("attachedTemplate") && s.contains("zoom"));
        let got = ids(&inspect(&mut after).unwrap().1);
        assert!(!got.contains(&"template-path") && !got.contains(&"external"));
    }

    #[test]
    fn rejects_non_office_and_oversize() {
        assert!(Pkg::open(Cursor::new(b"not a zip".to_vec())).is_err());
        let data = build(&[("hello.txt", "x")]);
        let mut pkg = Pkg::open(Cursor::new(data)).unwrap();
        assert!(inspect(&mut pkg).is_err());
        // 宣言より大きく展開される部品は上限で止まる
        let big = "a".repeat((PART_LIMIT + 10) as usize);
        let data = build(&[
            ("[Content_Types].xml", "<Types/>"),
            ("word/document.xml", &big),
        ]);
        let mut pkg = Pkg::open(Cursor::new(data)).unwrap();
        assert!(inspect(&mut pkg).unwrap_err().contains("大きすぎる"));
    }

    #[test]
    fn unknown_ids_do_nothing() {
        let mut pkg = Pkg::open(Cursor::new(sample_sheet())).unwrap();
        let mut out = Cursor::new(Vec::new());
        // 調べて見つからなかった項目・消せない項目は何もしない
        let done = clean_to(
            &mut pkg,
            &["notes".into(), "hidden-sheets".into()],
            &mut out,
        )
        .unwrap();
        assert!(done.is_empty());
    }

    #[test]
    fn clean_path_writes_copy_next_to_original() {
        let dir = std::env::temp_dir().join(format!("share-check-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("見積.xlsx");
        std::fs::write(&src, sample_sheet()).unwrap();
        let before = std::fs::read(&src).unwrap();
        let r = clean_path(&src, &["props-personal".into()]).unwrap();
        assert!(r.output.ends_with("見積_共有用.xlsx"));
        assert_eq!(
            std::fs::read(&src).unwrap(),
            before,
            "元のファイルが変わった"
        );
        assert!(!r.after.findings.iter().any(|f| f.id == "props-personal"));
        let r2 = clean_path(&src, &["props-personal".into()]).unwrap();
        assert!(r2.output.ends_with("見積_共有用 (2).xlsx"));
        assert!(clean_path(&src, &["../etc".into()]).is_err());
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 英語の画面では、見出し・説明・値の書き方とコピーの名前が英語になる（ファイルから読んだ値はそのまま）
    #[test]
    fn english_texts_and_copy_suffix() {
        use crate::i18n::{with, Lang};
        let has_kana = |s: &str| {
            s.chars()
                .any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || c == '「' || c == '、')
        };
        with(Lang::En, || {
            let mut pkg = Pkg::open(Cursor::new(sample_sheet())).unwrap();
            let (kind, f, _) = inspect(&mut pkg).unwrap();
            assert_eq!(kind.label(), "Spreadsheet");
            for x in &f {
                assert!(!has_kana(&x.title) && !has_kana(&x.detail), "{x:?}");
                assert!(x.how_to.as_deref().is_none_or(|h| !has_kana(h)), "{x:?}");
            }
            let p = f.iter().find(|x| x.id == "props-personal").unwrap();
            assert_eq!(p.title, "Author and other names");
            assert!(p.items.contains(&"Author: 山田 太郎".to_string()));
            assert!(p.items.contains(&"Company: ハシト商事".to_string()));
            let hr = f.iter().find(|x| x.id == "hidden-rows").unwrap();
            assert_eq!(hr.items, ["\"一覧\": hidden rows: 1, hidden columns: 3"]);
            let c = f.iter().find(|x| x.id == "comments").unwrap();
            assert_eq!(c.items, ["1 comment", "Written by: 山田 太郎"]);

            let dir =
                std::env::temp_dir().join(format!("share-check-test-en-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let src = dir.join("quote.xlsx");
            std::fs::write(&src, sample_sheet()).unwrap();
            let r = clean_path(&src, &["props-personal".into()]).unwrap();
            assert!(r.output.ends_with("quote_share.xlsx"), "{}", r.output);
            assert_eq!(r.after.kind_label, "Spreadsheet");
            let r2 = clean_path(&src, &["props-personal".into()]).unwrap();
            assert!(r2.output.ends_with("quote_share (2).xlsx"));
            assert_eq!(
                clean_path(&src, &["../etc".into()]).unwrap_err(),
                "An item that cannot be removed was specified"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        });
        // 抜けたら日本語に戻る
        assert_eq!(Kind::Sheet.label(), "表計算");
    }
}
