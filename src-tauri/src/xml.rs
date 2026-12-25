//! Office Open XML の部品（XML）を読む・書き換えるための小さな道具。
//! 読むときは文字参照を自前で戻し、書き換えるときは触らない部分のバイト列をそのまま書き戻す。

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use quick_xml::writer::Writer;

pub enum Node {
    Open {
        local: String,
        attrs: Vec<(String, String)>,
        empty: bool,
    },
    Close {
        local: String,
    },
    Text(String),
}

fn err(e: impl std::fmt::Display) -> String {
    trf!("XML を読めませんでした（{e}）", "Could not read XML ({e})")
}

/// 先頭の BOM を外す（書き戻すときに付け直すため、外したかどうかも返す）
fn strip_bom(xml: &str) -> (&str, bool) {
    match xml.strip_prefix('\u{feff}') {
        Some(s) => (s, true),
        None => (xml, false),
    }
}

/// `&amp;` などの文字参照を戻す
pub fn unescape(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find(';') {
            Some(j) if j <= 10 => {
                out.push_str(
                    &resolve_ref(&after[..j]).unwrap_or_else(|| format!("&{};", &after[..j])),
                );
                rest = &after[j + 1..];
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn resolve_ref(name: &str) -> Option<String> {
    Some(match name {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        _ => {
            let n = if let Some(h) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                u32::from_str_radix(h, 16).ok()?
            } else {
                name.strip_prefix('#')?.parse().ok()?
            };
            char::from_u32(n)?.to_string()
        }
    })
}

fn local_of(qname: &str) -> String {
    match qname.rfind(':') {
        Some(i) => qname[i + 1..].to_string(),
        None => qname.to_string(),
    }
}

fn attrs_of(e: &BytesStart) -> Vec<(String, String)> {
    e.attributes()
        .flatten()
        .map(|a| (local_of(a.key.as_ref()), unescape(&a.value)))
        .collect()
}

/// 要素の開始・終了・文字を順に渡す
pub fn walk(xml: &str, mut f: impl FnMut(Node)) -> Result<(), String> {
    let (xml, _) = strip_bom(xml);
    let mut r = Reader::from_str(xml);
    loop {
        match r.read_event().map_err(err)? {
            Event::Eof => break,
            Event::Start(e) => f(Node::Open {
                local: local_of(e.name().as_ref()),
                attrs: attrs_of(&e),
                empty: false,
            }),
            Event::Empty(e) => {
                let local = local_of(e.name().as_ref());
                f(Node::Open {
                    local: local.clone(),
                    attrs: attrs_of(&e),
                    empty: true,
                });
                f(Node::Close { local });
            }
            Event::End(e) => f(Node::Close {
                local: local_of(e.name().as_ref()),
            }),
            Event::Text(t) => f(Node::Text(unescape(&t))),
            Event::CData(t) => f(Node::Text(t.to_string())),
            Event::GeneralRef(r) => {
                let name = r.to_string();
                f(Node::Text(
                    resolve_ref(&name).unwrap_or_else(|| format!("&{name};")),
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// 指定した名前（名前空間の接頭辞を除いた名前）の要素の文字を、出てきた順に返す
pub fn element_texts(xml: &str, names: &[&str]) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur: Option<(String, usize, String)> = None;
    let mut depth = 0usize;
    walk(xml, |n| match n {
        Node::Open { local, .. } => {
            depth += 1;
            if cur.is_none() && names.contains(&local.as_str()) {
                cur = Some((local, depth, String::new()));
            }
        }
        Node::Close { .. } => {
            if let Some((_, d, _)) = &cur {
                if *d == depth {
                    let (name, _, text) = cur.take().unwrap();
                    out.push((name, text));
                }
            }
            depth = depth.saturating_sub(1);
        }
        Node::Text(t) => {
            if let Some((_, _, buf)) = &mut cur {
                buf.push_str(&t);
            }
        }
    })?;
    Ok(out)
}

/// 指定した名前の要素の属性を、出てきた順に返す
pub fn elements(xml: &str, name: &str) -> Result<Vec<Vec<(String, String)>>, String> {
    let mut out = Vec::new();
    walk(xml, |n| {
        if let Node::Open { local, attrs, .. } = n {
            if local == name {
                out.push(attrs);
            }
        }
    })?;
    Ok(out)
}

fn finish(w: Writer<Vec<u8>>, bom: bool) -> Result<String, String> {
    let body = String::from_utf8(w.into_inner()).map_err(err)?;
    Ok(if bom { format!("\u{feff}{body}") } else { body })
}

/// `drop` が true を返した要素を、中身ごと取り除く
pub fn remove_elements(
    xml: &str,
    mut drop: impl FnMut(&str, &[(String, String)]) -> bool,
) -> Result<String, String> {
    let (xml, bom) = strip_bom(xml);
    let mut r = Reader::from_str(xml);
    let mut w = Writer::new(Vec::with_capacity(xml.len()));
    let mut skip = 0usize;
    loop {
        let ev = r.read_event().map_err(err)?;
        match &ev {
            Event::Eof => break,
            Event::Start(e) => {
                if skip > 0 {
                    skip += 1;
                    continue;
                }
                if drop(&local_of(e.name().as_ref()), &attrs_of(e)) {
                    skip = 1;
                    continue;
                }
            }
            Event::End(_) => {
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
            }
            Event::Empty(e) => {
                if skip > 0 || drop(&local_of(e.name().as_ref()), &attrs_of(e)) {
                    continue;
                }
            }
            _ => {
                if skip > 0 {
                    continue;
                }
            }
        }
        w.write_event(ev).map_err(err)?;
    }
    finish(w, bom)
}

/// `container` 要素のうち、中に `needle` 要素を含むものを丸ごと取り除く。
/// `container` の外にある `needle` もそのまま取り除く
pub fn remove_containing(xml: &str, container: &str, needle: &str) -> Result<String, String> {
    let (xml, bom) = strip_bom(xml);
    let mut r = Reader::from_str(xml);
    let mut w = Writer::new(Vec::with_capacity(xml.len()));
    let mut buf: Vec<Event<'static>> = Vec::new();
    let mut depth = 0usize; // container の中での深さ（0 = 外）
    let mut found = false;
    let mut skip = 0usize; // container の外にある needle を飛ばす深さ
    loop {
        let ev = r.read_event().map_err(err)?;
        if matches!(ev, Event::Eof) {
            break;
        }
        if depth > 0 {
            match &ev {
                Event::Start(e) => {
                    depth += 1;
                    found |= local_of(e.name().as_ref()) == needle;
                }
                Event::Empty(e) => found |= local_of(e.name().as_ref()) == needle,
                Event::End(_) => depth -= 1,
                _ => {}
            }
            buf.push(ev.into_owned());
            if depth == 0 {
                if !found {
                    for e in buf.drain(..) {
                        w.write_event(e).map_err(err)?;
                    }
                }
                buf.clear();
                found = false;
            }
            continue;
        }
        if skip > 0 {
            match &ev {
                Event::Start(_) => skip += 1,
                Event::End(_) => skip -= 1,
                _ => {}
            }
            continue;
        }
        match &ev {
            Event::Start(e) if local_of(e.name().as_ref()) == container => {
                depth = 1;
                buf.push(ev.into_owned());
                continue;
            }
            Event::Start(e) if local_of(e.name().as_ref()) == needle => {
                skip = 1;
                continue;
            }
            Event::Empty(e) if local_of(e.name().as_ref()) == needle => continue,
            _ => {}
        }
        w.write_event(ev).map_err(err)?;
    }
    finish(w, bom)
}

/// `text` 要素（例: a:t）の文字を空にする。`except` 要素（例: a:fld = スライド番号などの自動の文字）の中は残す
pub fn clear_texts(xml: &str, text: &str, except: &str) -> Result<String, String> {
    let (xml, bom) = strip_bom(xml);
    let mut r = Reader::from_str(xml);
    let mut w = Writer::new(Vec::with_capacity(xml.len()));
    let mut in_except = 0usize;
    let mut in_text = 0usize;
    loop {
        let ev = r.read_event().map_err(err)?;
        match &ev {
            Event::Eof => break,
            Event::Start(e) => {
                let l = local_of(e.name().as_ref());
                if l == except {
                    in_except += 1;
                } else if l == text && in_except == 0 {
                    in_text += 1;
                }
            }
            Event::End(e) => {
                let l = local_of(e.name().as_ref());
                if l == except && in_except > 0 {
                    in_except -= 1;
                } else if l == text && in_except == 0 && in_text > 0 {
                    in_text -= 1;
                }
            }
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {
                if in_text > 0 && in_except == 0 {
                    continue;
                }
            }
            _ => {}
        }
        w.write_event(ev).map_err(err)?;
    }
    finish(w, bom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unescape_refs() {
        assert_eq!(
            unescape("a &amp; b &lt;&#x41;&#66;&gt; &bogus; &"),
            "a & b <AB> &bogus; &"
        );
    }

    #[test]
    fn texts_and_removal() {
        let x = r#"<?xml version="1.0"?><cp:coreProperties xmlns:cp="c" xmlns:dc="d"><dc:creator>山田 &amp; 太郎</dc:creator><dc:title>見積</dc:title><cp:lastModifiedBy/></cp:coreProperties>"#;
        let t = element_texts(x, &["creator", "title", "lastModifiedBy"]).unwrap();
        assert_eq!(t[0], ("creator".into(), "山田 & 太郎".into()));
        assert_eq!(t[2], ("lastModifiedBy".into(), "".into()));
        let y = remove_elements(x, |l, _| l == "creator" || l == "lastModifiedBy").unwrap();
        assert!(
            !y.contains("creator")
                && !y.contains("lastModifiedBy")
                && y.contains("<dc:title>見積</dc:title>")
        );
        assert!(y.starts_with("<?xml"));
    }

    #[test]
    fn removes_alternate_content_with_abs_path() {
        let x = r#"<workbook><fileVersion/><mc:AlternateContent xmlns:mc="m"><mc:Choice Requires="x15"><x15ac:absPath url="C:\Users\taro\" xmlns:x15ac="a"/></mc:Choice></mc:AlternateContent><mc:AlternateContent><mc:Choice><keep/></mc:Choice></mc:AlternateContent><sheets/></workbook>"#;
        let y = remove_containing(x, "AlternateContent", "absPath").unwrap();
        assert!(!y.contains("absPath") && !y.contains("taro"));
        assert!(y.contains("<keep/>") && y.contains("<sheets/>") && y.contains("<fileVersion/>"));
    }

    #[test]
    fn clears_note_text_but_keeps_fields() {
        let x = r#"<p:notes><a:p><a:r><a:t>社外秘 &amp; メモ</a:t></a:r><a:fld type="slidenum"><a:t>3</a:t></a:fld></a:p></p:notes>"#;
        let y = clear_texts(x, "t", "fld").unwrap();
        assert!(!y.contains("社外秘") && !y.contains("&amp;"));
        assert!(y.contains("<a:t></a:t>") && y.contains("<a:t>3</a:t>"));
    }

    #[test]
    fn keeps_bom() {
        let x = "\u{feff}<a><b/></a>";
        assert!(remove_elements(x, |l, _| l == "b")
            .unwrap()
            .starts_with('\u{feff}'));
        assert_eq!(element_texts(x, &["a"]).unwrap().len(), 1);
    }
}
