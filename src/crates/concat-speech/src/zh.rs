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

/// `words` with their Chinese in Taiwan's characters and cut into real
/// words, each timed by the characters it is made of; others as they
/// were. Chinese is heard a character at a time, each with its own time:
/// a run of them - up to a pause or a stop - is converted and cut
/// together, and a word runs from its first character's start to its
/// last's end.
pub fn taiwan(words: Vec<Word>) -> Vec<Word> {
    let mut out = Vec::with_capacity(words.len());
    let mut run: Vec<Word> = Vec::new();
    for word in words {
        let chinese = word.text.chars().any(is_cjk);
        let apart = run.last().is_some_and(|last| {
            word.start - last.end >= crate::words::PAUSE
                || last.text.trim_end().ends_with(['，', '。', '！', '？', '；', ',', '.', '!', '?'])
        });
        if !chinese || apart {
            flush(&mut run, &mut out);
        }
        if chinese {
            run.push(word);
        } else {
            out.push(word);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// A run of Chinese heard, converted and cut into words.
fn flush(run: &mut Vec<Word>, out: &mut Vec<Word>) {
    if run.is_empty() {
        return;
    }
    let words = std::mem::take(run);
    // Every character with its time: a word's, shared out over the
    // characters said in it; a mark takes none.
    let mut chars: Vec<(char, f64, f64)> = Vec::new();
    for word in &words {
        let text = word.text.trim();
        let said = text.chars().filter(|c| c.is_alphanumeric()).count().max(1) as f64;
        let span = (word.end - word.start).max(0.0);
        let mut done = 0.0;
        for c in text.chars().filter(|c| !c.is_whitespace()) {
            let start = word.start + span * done / said;
            if c.is_alphanumeric() {
                done += 1.0;
            }
            chars.push((c, start, word.start + span * done / said));
        }
    }
    let text: String = chars.iter().map(|c| c.0).collect();
    let converted = taiwan_text(&text);
    let template = &words[0];
    if converted.chars().count() != chars.len() {
        // The count changed under conversion: each word converted on its
        // own keeps its time.
        for word in &words {
            out.push(Word {
                text: taiwan_text(word.text.trim()),
                ..word.clone()
            });
        }
        return;
    }
    let mut at = 0usize;
    for piece in cut(&converted) {
        let n = piece.chars().count();
        let (from, to) = (at, (at + n).min(chars.len()));
        at = to;
        if from >= to {
            continue;
        }
        let start = chars[from].1;
        let end = chars[to - 1].2.max(start);
        out.push(Word {
            start,
            end,
            text: piece,
            ..template.clone()
        });
    }
}

/// `text` cut into its words; see `cut`.
pub fn pieces(text: &str) -> Vec<String> {
    cut(text)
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
