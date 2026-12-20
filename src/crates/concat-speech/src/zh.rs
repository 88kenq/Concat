// SPDX-License-Identifier: AGPL-3.0-or-later

//! Chinese as it is read in Taiwan: what whisper heard, in Traditional
//! characters with Taiwan's words (软件 → 軟體, 出租车 → 計程車), cut
//! into real words, so a line or a screen never breaks inside one
//! ("我不" on one screen, "知道" on the next).
//!
//! Whisper hands a Chinese line over as one long "word" (there are no
//! spaces for it to part words at), timed as a whole. Here the line is
//! converted, cut into words with jieba, and its time shared out over
//! them by their characters; each word is later sung a character at a
//! time (see `concat_host::captions`).

use std::sync::OnceLock;

use concat_doc::model::is_cjk;

use crate::words::Word;

fn jieba() -> &'static jieba_rs::Jieba {
    static JIEBA: OnceLock<jieba_rs::Jieba> = OnceLock::new();
    JIEBA.get_or_init(jieba_rs::Jieba::new)
}

/// One-character words that lean on the word after them: a line is not
/// broken after them ("不 / 知道").
const LEAN_ON_NEXT: &[&str] = &["不", "沒", "別", "未", "很", "太", "最", "更", "被", "把", "這", "那"];
/// One-character words that lean on the word before them: a line does not
/// start with them ("我 / 的").
const LEAN_ON_LAST: &[&str] = &[
    "的", "了", "吧", "嗎", "呢", "啊", "呀", "喔", "哦", "啦", "著", "過", "們", "得", "地",
];

/// `text` in Traditional Chinese as Taiwan writes it.
pub fn taiwan_text(text: &str) -> String {
    zhconv::zhconv(text, zhconv::Variant::ZhTW)
}

/// `words` with every Chinese one in Taiwan's characters and cut into
/// real words, each timed by its share of the characters; others as
/// they were.
pub fn taiwan(words: Vec<Word>) -> Vec<Word> {
    let mut out = Vec::with_capacity(words.len());
    for word in words {
        if !word.text.chars().any(is_cjk) {
            out.push(word);
            continue;
        }
        let text = taiwan_text(word.text.trim());
        let pieces = cut(&text);
        let total: usize = pieces.iter().map(|p| weight(p)).sum::<usize>().max(1);
        let span = (word.end - word.start).max(0.0);
        let mut done = 0usize;
        for piece in pieces {
            let w = weight(&piece);
            let start = word.start + span * done as f64 / total as f64;
            done += w;
            let end = word.start + span * done as f64 / total as f64;
            out.push(Word {
                start,
                end,
                text: piece,
                ..word.clone()
            });
        }
    }
    out
}

/// How long a piece takes to say, in characters said: punctuation takes
/// no time.
fn weight(piece: &str) -> usize {
    piece.chars().filter(|c| c.is_alphanumeric()).count()
}

/// `text` cut into the words a line may break between: jieba's words,
/// punctuation kept on the word before it, a word that leans on the next
/// joined to it and one that leans on the last joined to that.
fn cut(text: &str) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    let mut lean_next = false;
    for token in jieba().cut(text, true) {
        let piece = token.word.trim();
        if piece.is_empty() {
            continue;
        }
        let mark = !piece.chars().any(char::is_alphanumeric);
        match pieces.last_mut() {
            Some(last) if mark || lean_next || LEAN_ON_LAST.contains(&piece) => {
                last.push_str(piece);
            }
            _ => pieces.push(piece.to_owned()),
        }
        lean_next = !mark && LEAN_ON_NEXT.contains(&piece);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str, start: f64, end: f64) -> Word {
        Word {
            start,
            end,
            text: text.to_owned(),
            confidence: 1.0,
            keyword: false,
        }
    }

    #[test]
    fn simplified_becomes_taiwan_traditional() {
        assert_eq!(taiwan_text("这个软件"), "這個軟體");
    }

    #[test]
    fn a_line_is_cut_into_words_that_keep_together() {
        let words = taiwan(vec![heard("我不知道这个软件的信息，好吗？", 0.0, 7.0)]);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert!(texts.contains(&"不知道"), "{texts:?}");
        assert!(!texts.iter().any(|t| *t == "的" || t.starts_with('，')), "{texts:?}");
        // The times run on, end to end, over the whole line.
        assert_eq!(words.first().unwrap().start, 0.0);
        assert!((words.last().unwrap().end - 7.0).abs() < 1e-9);
        assert!(words.windows(2).all(|p| (p[0].end - p[1].start).abs() < 1e-9));
    }

    #[test]
    fn other_languages_are_left_alone() {
        let words = taiwan(vec![heard("hello", 0.0, 1.0)]);
        assert_eq!(words[0].text, "hello");
    }
}
