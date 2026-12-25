//! 画面に出す文字の言語（日本語 / 英語）。
//! 画面はコマンドを呼ぶたびに言語を渡し、Rust 側はそのスレッドで処理する間だけ切り替える（既定は日本語）。
//! 文字は使う場所に `tr!("日本語", "English")`（固定の文字）・`trf!(…)`（format! と同じ）で並べて書く。

use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Ja,
    En,
}

impl Lang {
    /// "en" / "en-US" などは英語、それ以外（"ja"・空・不明）は日本語
    pub fn parse(s: &str) -> Lang {
        if s.trim().to_ascii_lowercase().starts_with("en") {
            Lang::En
        } else {
            Lang::Ja
        }
    }
}

thread_local! {
    static LANG: Cell<Lang> = const { Cell::new(Lang::Ja) };
}

pub fn current() -> Lang {
    LANG.with(|l| l.get())
}

pub fn is_en() -> bool {
    current() == Lang::En
}

/// `f` を動かす間だけ、このスレッドの言語を `lang` にする
pub fn with<T>(lang: Lang, f: impl FnOnce() -> T) -> T {
    struct Restore(Lang);
    impl Drop for Restore {
        fn drop(&mut self) {
            LANG.with(|l| l.set(self.0));
        }
    }
    let _restore = Restore(LANG.with(|l| l.replace(lang)));
    f()
}

/// Windows の表示言語。日本語なら "ja"、それ以外は "en"
pub fn system() -> &'static str {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        // LANGID の下位 10 ビットが主言語。0x11 = 日本語
        let id = unsafe { GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x11 {
            "ja"
        } else {
            "en"
        }
    }
    #[cfg(not(windows))]
    {
        if std::env::var("LANG").unwrap_or_default().starts_with("ja") {
            "ja"
        } else {
            "en"
        }
    }
}

/// 固定の文字（&'static str）
macro_rules! tr {
    ($ja:literal, $en:literal) => {
        if $crate::i18n::is_en() {
            $en
        } else {
            $ja
        }
    };
}

/// format! と同じ書き方で、言語ごとの文字を作る（String）
macro_rules! trf {
    ($ja:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::i18n::is_en() {
            format!($en $(, $a)*)
        } else {
            format!($ja $(, $a)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_only_inside_with() {
        assert_eq!(current(), Lang::Ja);
        let n = 3;
        let s = with(Lang::En, || trf!("{n} 件", "{n} items"));
        assert_eq!(s, "3 items");
        assert_eq!(trf!("{n} 件", "{n} items"), "3 件");
        assert_eq!(tr!("はい", "Yes"), "はい");
        assert_eq!(Lang::parse("en-US"), Lang::En);
        assert_eq!(Lang::parse("ja-JP"), Lang::Ja);
        assert_eq!(Lang::parse(""), Lang::Ja);
    }
}
