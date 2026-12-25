// SPDX-License-Identifier: AGPL-3.0-or-later

//! A song's captions, the way a KTV screen shows them: one line of the
//! lyrics a caption, up a moment before it is sung, each character lit
//! the instant it is sung.
//!
//! Three things make a song unlike speech. Its lines are the lyric's
//! lines, not what fits a reading pace, so they are cut where the singer
//! stops and never re-laid by length alone. Its words are held, some for
//! seconds, so a line's time is never shared out evenly: each character
//! keeps the time it was heard at. And its lyrics are often known: pasted
//! in, they are the words shown - every one of them, whatever was heard -
//! and what was heard only says when ([`align`]).
//!
//! When the sound heard is the singing alone (the vocals parted from the
//! music first), the instant a phrase starts is plain in it: silence, then
//! voice. A character said to start in the silence before that instant, or
//! a little after it, is moved onto it ([`snap`]), so a line is never lit
//! late.

use concat_doc::model::{is_cjk, word_spans};
use pinyin::ToPinyin;
use serde::{Deserialize, Serialize};

use crate::transcribe::Segment;
use crate::words::Word;

/// A transcription asked for as a song's.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SongRequest {
    /// The sound is the singing alone, parted from the music: phrase
    /// starts are found in it.
    pub isolated: bool,
    /// The lyrics, a line a caption, when they are known: the words shown
    /// are these, timed by what is heard.
    pub lyrics: Option<String>,
}

/// One thing sung at one moment: a Chinese character, or a word of a
/// language written with spaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    /// As it is shown, without punctuation unless typed with it.
    pub text: String,
    /// Seconds from the window's start.
    pub start: f64,
    /// Seconds from the window's start.
    pub end: f64,
    /// The singer stops after it: punctuation, or the end of a line heard.
    pub stop: bool,
    /// A space was typed before it, inside its line: where whoever wrote
    /// the lyrics out heard the singer pause.
    pub gap: bool,
}

/// A line of the song: what is shown, and its units in order. Every unit
/// is one of `text`'s `word_spans`, by its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The line as shown.
    pub text: String,
    /// What is sung in it, each timed.
    pub units: Vec<Unit>,
}

/// The most characters a line heard holds before it is cut in two: what
/// reads at a glance across a screen at a KTV size.
const LINE_CHARS: usize = 14;
/// A silence this long inside a line heard ends the line.
const BREATH: f64 = 0.7;
/// A line comes up this long before it is sung, where there is room.
const LEAD: f64 = 0.6;
/// And stays this long after, where there is room.
const HOLD: f64 = 0.35;
/// A character with no time of its own is given this long.
const STEP: f64 = 0.3;

fn stops(c: char) -> bool {
    matches!(
        c,
        ',' | '.' | '!' | '?' | ';' | ':' | '，' | '。' | '！' | '？' | '；' | '：' | '、' | '…'
            | '~' | '～'
    )
}

fn sung(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || *c == '\'' || *c == '’')
        .collect()
}

/// What was heard, line by line, as units: each word's characters given
/// its time in even shares (a Chinese word heard is one character, so its
/// time is its own), punctuation taken off and kept as a stop. With
/// `taiwan`, Chinese is set in Taiwan's characters a line at a time, so
/// words of two characters convert as words.
pub fn units(lines: &[Segment], taiwan: bool) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    for line in lines {
        let first = out.len();
        for word in &line.words {
            let spans: Vec<(String, u32, u32)> = word_spans(word.text.trim())
                .into_iter()
                .collect();
            let said: Vec<&(String, u32, u32)> = spans
                .iter()
                .filter(|span| span.0.chars().any(char::is_alphanumeric))
                .collect();
            if said.is_empty() {
                if let Some(last) = out.last_mut() {
                    last.stop |= word.text.chars().any(stops);
                }
                continue;
            }
            let n = said.len() as f64;
            let span = (word.end - word.start).max(0.0);
            for (k, piece) in said.iter().enumerate() {
                out.push(Unit {
                    text: sung(&piece.0),
                    start: word.start + span * k as f64 / n,
                    end: word.start + span * (k + 1) as f64 / n,
                    stop: piece.0.chars().any(stops),
                    gap: false,
                });
            }
        }
        if let Some(last) = out.last_mut() {
            last.stop = true;
        }
        if taiwan {
            to_taiwan(&mut out[first..]);
        }
    }
    // In order, whatever the recogniser's times said.
    let mut floor = 0.0f64;
    for unit in &mut out {
        unit.start = unit.start.max(floor);
        unit.end = unit.end.max(unit.start);
        floor = unit.start;
    }
    out
}

/// A line's Chinese units in Taiwan's characters: converted together,
/// and handed back a character a unit where the count holds, else each on
/// its own.
fn to_taiwan(units: &mut [Unit]) {
    let single = |unit: &Unit| {
        let mut chars = unit.text.chars();
        matches!((chars.next(), chars.next()), (Some(c), None) if is_cjk(c))
    };
    let at: Vec<usize> = (0..units.len()).filter(|i| single(&units[*i])).collect();
    let joined: String = at.iter().map(|i| units[*i].text.as_str()).collect();
    let converted: Vec<char> = crate::zh::taiwan_text(&joined).chars().collect();
    if converted.len() == at.len() {
        for (i, c) in at.into_iter().zip(converted) {
            units[i].text = c.to_string();
        }
    } else {
        for i in at {
            units[i].text = crate::zh::taiwan_text(&units[i].text);
        }
    }
}

fn wide(text: &str) -> usize {
    // A Chinese character is two letters wide, near enough.
    let cjk = text.chars().filter(|c| is_cjk(*c)).count();
    cjk + (text.chars().count() - cjk).div_ceil(2)
}

/// `units` shown: side by side where both are Chinese, a space between
/// otherwise.
fn shown(units: &[Unit]) -> String {
    let mut text = String::new();
    for unit in units {
        let apart = text.chars().last().is_some_and(|last| {
            !(is_cjk(last) && unit.text.chars().next().is_some_and(is_cjk))
        });
        if apart {
            text.push(' ');
        }
        text.push_str(&unit.text);
    }
    text
}

/// What was heard as the song's lines, with no lyrics to go by: cut where
/// the singer stops - punctuation, a line's end, a breath - with a line too
/// long for the screen cut again between words, as evenly as they allow,
/// and a scrap of a character or two joined to the line it belongs with.
pub fn phrases(units: Vec<Unit>) -> Vec<Line> {
    let mut runs: Vec<Vec<Unit>> = Vec::new();
    let mut run: Vec<Unit> = Vec::new();
    let count = units.len();
    let starts: Vec<f64> = units.iter().map(|unit| unit.start).collect();
    for (index, unit) in units.into_iter().enumerate() {
        let breath = index + 1 < count && starts[index + 1] - unit.end >= BREATH;
        let ends = unit.stop || breath;
        run.push(unit);
        if ends {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    // A scrap goes with the line before it when it follows close, else
    // with the one after.
    let mut joined: Vec<Vec<Unit>> = Vec::new();
    let mut index = 0;
    while index < runs.len() {
        let run = std::mem::take(&mut runs[index]);
        let scrap = run.iter().map(|unit| wide(&unit.text)).sum::<usize>() <= 2;
        let fits = |a: &[Unit], b: &[Unit]| {
            a.iter().chain(b).map(|unit| wide(&unit.text)).sum::<usize>() <= LINE_CHARS
        };
        if scrap
            && let Some(last) = joined.last_mut()
            && run[0].start - last[last.len() - 1].end < BREATH
            && fits(last, &run)
        {
            last.extend(run);
        } else if scrap
            && index + 1 < runs.len()
            && runs[index + 1][0].start - run[run.len() - 1].end < BREATH
            && fits(&run, &runs[index + 1])
        {
            let mut with = run;
            with.append(&mut runs[index + 1]);
            runs[index + 1] = with;
        } else {
            joined.push(run);
        }
        index += 1;
    }
    let mut lines = Vec::new();
    for run in joined {
        for part in fit(run) {
            lines.push(Line {
                text: shown(&part),
                units: part,
            });
        }
    }
    lines
}

/// A run cut to lines the screen holds: into as few as do, at the breaks
/// between words nearest to even.
fn fit(run: Vec<Unit>) -> Vec<Vec<Unit>> {
    let total: usize = run.iter().map(|unit| wide(&unit.text)).sum();
    if total <= LINE_CHARS || run.len() < 2 {
        return vec![run];
    }
    let parts = total.div_ceil(LINE_CHARS);
    // Where a cut may fall: after unit i, when a word ends there.
    let text: String = run.iter().map(|unit| unit.text.as_str()).collect();
    let mut may = vec![false; run.len()];
    let mut ends = std::collections::HashSet::new();
    let mut chars = 0usize;
    for piece in crate::zh::pieces(&text) {
        chars += piece.chars().count();
        ends.insert(chars);
    }
    let mut chars = 0usize;
    let cjk = |unit: &Unit| unit.text.chars().all(is_cjk);
    for (i, unit) in run.iter().enumerate() {
        chars += unit.text.chars().count();
        // Between two words written with spaces, always.
        let spaced = !cjk(unit) || run.get(i + 1).is_some_and(|next| !cjk(next));
        may[i] = spaced || ends.contains(&chars);
    }
    let mut cuts = Vec::new();
    let mut seen = 0usize;
    let mut next = 1usize;
    for (i, unit) in run.iter().enumerate() {
        seen += wide(&unit.text);
        if next < parts && i + 1 < run.len() && seen * parts >= total * next && may[i] {
            cuts.push(i + 1);
            next += 1;
        }
    }
    let mut out = Vec::new();
    let mut rest = run;
    for cut in cuts.into_iter().rev() {
        out.push(rest.split_off(cut));
    }
    out.push(rest);
    out.reverse();
    out
}

/// The lyrics' lines worth showing: tags of a timed lyric file
/// (`[01:23.45]`) taken off, blank lines and credit lines (`作詞：…`)
/// left out.
pub fn lyric_lines(lyrics: &str) -> Vec<String> {
    lyrics
        .lines()
        .map(|line| {
            let mut rest = line.trim();
            while rest.starts_with('[')
                && let Some(close) = rest.find(']')
                && rest[1..close]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '.' | ' ' | '-'))
            {
                rest = rest[close + 1..].trim_start();
            }
            rest.trim().to_owned()
        })
        .filter(|line| line.chars().any(char::is_alphanumeric))
        .filter(|line| {
            const CREDITS: &[&str] = &[
                "作詞", "作词", "作曲", "編曲", "编曲", "填詞", "填词", "演唱", "原唱", "監製",
                "监制", "製作", "制作", "詞", "词", "曲", "lyrics", "music", "composer",
            ];
            let head: String = line
                .chars()
                .take_while(|c| !matches!(c, ':' | '：'))
                .collect::<String>()
                .trim()
                .to_lowercase();
            let credit = head.len() < line.trim().len() && CREDITS.contains(&head.as_str());
            !credit
        })
        .collect()
}

/// What two units are compared by: a Chinese character by its sound, tone
/// aside - what a recogniser gets wrong in a song is a character for one
/// that sounds like it - and anything else by its letters.
fn key(text: &str) -> String {
    let plain = sung(text).to_lowercase();
    let mut chars = plain.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && let Some(sound) = c.to_pinyin()
    {
        return sound.plain().to_owned();
    }
    plain
}

/// The lyrics as the song's lines, timed by what was heard: the two are
/// matched end to end, character by character (a character for one that
/// sounds the same still matches), and each of the lyrics' takes the time
/// of the one it matched. Those that matched nothing - misheard, or not
/// heard at all - are placed between their neighbours, on what was heard
/// there when something was.
pub fn align(lyrics: &str, heard: &[Unit]) -> Vec<Line> {
    struct Lyric {
        line: usize,
        text: String,
        gap: bool,
    }
    let texts = lyric_lines(lyrics);
    let mut sung_units: Vec<Lyric> = Vec::new();
    for (line, text) in texts.iter().enumerate() {
        let mut before: Option<u32> = None;
        for (span, from, to) in word_spans(text) {
            if span.chars().any(char::is_alphanumeric) {
                let gap = before.is_some_and(|end| from > end);
                sung_units.push(Lyric { line, text: span, gap });
            }
            before = Some(to);
        }
    }
    let (n, m) = (sung_units.len(), heard.len());
    if n == 0 {
        return Vec::new();
    }
    let lyric_keys: Vec<String> = sung_units.iter().map(|unit| key(&unit.text)).collect();
    let lyric_plain: Vec<String> = sung_units
        .iter()
        .map(|unit| crate::zh::taiwan_text(&sung(&unit.text).to_lowercase()))
        .collect();
    let heard_keys: Vec<String> = heard.iter().map(|unit| key(&unit.text)).collect();
    let heard_plain: Vec<String> = heard
        .iter()
        .map(|unit| crate::zh::taiwan_text(&sung(&unit.text).to_lowercase()))
        .collect();
    const EXACT: i32 = 3;
    const SOUND: i32 = 2;
    const MISS: i32 = -1;
    const GAP: i32 = -1;
    let score = |i: usize, j: usize| {
        if lyric_plain[i] == heard_plain[j] {
            EXACT
        } else if lyric_keys[i] == heard_keys[j] {
            SOUND
        } else {
            MISS
        }
    };
    let width = m + 1;
    let mut best = vec![0i32; (n + 1) * width];
    for i in 1..=n {
        best[i * width] = GAP * i as i32;
    }
    for j in 1..=m {
        best[j] = GAP * j as i32;
    }
    for i in 1..=n {
        for j in 1..=m {
            let pair = best[(i - 1) * width + j - 1] + score(i - 1, j - 1);
            let skip_lyric = best[(i - 1) * width + j] + GAP;
            let skip_heard = best[i * width + j - 1] + GAP;
            best[i * width + j] = pair.max(skip_lyric).max(skip_heard);
        }
    }
    // The heard unit each of the lyrics' matched, if any.
    let mut matched: Vec<Option<usize>> = vec![None; n];
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        let here = best[i * width + j];
        let s = score(i - 1, j - 1);
        if here == best[(i - 1) * width + j - 1] + s {
            if s > 0 {
                matched[i - 1] = Some(j - 1);
            }
            i -= 1;
            j -= 1;
        } else if here == best[(i - 1) * width + j] + GAP {
            i -= 1;
        } else {
            j -= 1;
        }
    }

    // Times: the matched ones theirs, the runs between placed.
    let mut times: Vec<Option<(f64, f64)>> = matched
        .iter()
        .map(|at| at.map(|j| (heard[j].start, heard[j].end)))
        .collect();
    let mut at = 0;
    while at < n {
        if times[at].is_some() {
            at += 1;
            continue;
        }
        let from = at;
        while at < n && times[at].is_none() {
            at += 1;
        }
        let to = at; // the run is from..to
        let before = from.checked_sub(1).and_then(|k| Some((k, matched[k]?)));
        let after = (to < n).then(|| matched[to].map(|j| (to, j))).flatten();
        let len = to - from;
        // What was heard between the two anchors, matched to nothing.
        // Past either end of the song only what is near counts: words
        // made up over an intro are not the lyrics' first line.
        let reach = len as f64;
        let between: Vec<usize> = match (before, after) {
            (Some((_, a)), Some((_, b))) => (a + 1..b).collect(),
            (Some((_, a)), None) => (a + 1..m)
                .filter(|j| heard[*j].start <= heard[a].end + reach)
                .collect(),
            (None, Some((_, b))) => (0..b)
                .filter(|j| heard[*j].start >= heard[b].start - reach)
                .collect(),
            (None, None) => (0..m).collect(),
        };
        if !between.is_empty() {
            // Onto those, in order, each sharing the time of the one it
            // falls on.
            let h = between.len();
            for k in 0..len {
                let on = between[k * h / len];
                let sharing: Vec<usize> = (0..len).filter(|q| between[q * h / len] == on).collect();
                let place = sharing.iter().position(|q| *q == k).unwrap_or(0) as f64;
                let share = sharing.len() as f64;
                let (s, e) = (heard[on].start, heard[on].end.max(heard[on].start));
                times[from + k] = Some((
                    s + (e - s) * place / share,
                    s + (e - s) * (place + 1.0) / share,
                ));
            }
            continue;
        }
        let t0 = before.map(|(_, a)| heard[a].end);
        let t1 = after.map(|(_, b)| heard[b].start);
        let (t0, t1) = match (t0, t1) {
            (Some(t0), Some(t1)) => (t0, t1.max(t0)),
            (Some(t0), None) => (t0, t0 + STEP * len as f64),
            (None, Some(t1)) => ((t1 - STEP * len as f64).max(0.0), t1),
            (None, None) => (0.0, STEP * len as f64),
        };
        // With no room between the two, room is made in the one before:
        // its second half.
        let t0 = match before {
            Some((_, a)) if t1 - t0 < 0.12 * len as f64 => {
                let half = heard[a].start + (heard[a].end - heard[a].start) * 0.5;
                half.max(t1 - STEP * len as f64).min(t0)
            }
            _ => t0,
        };
        let step = STEP.min((t1 - t0) / len as f64);
        // Those of the line before follow it; those of the line after lead
        // into it; whole lines between are spread over what is left.
        let head_line = before.map(|(k, _)| sung_units[k].line);
        let tail_line = after.map(|(k, _)| sung_units[k].line);
        let head = (from..to)
            .take_while(|k| Some(sung_units[*k].line) == head_line)
            .count();
        let tail = (from + head..to)
            .rev()
            .take_while(|k| Some(sung_units[*k].line) == tail_line)
            .count();
        let middle = len - head - tail;
        for k in 0..head {
            let s = t0 + step * k as f64;
            times[from + k] = Some((s, s + step));
        }
        for k in 0..tail {
            let s = t1 - step * (tail - k) as f64;
            times[to - tail + k] = Some((s, s + step));
        }
        if middle > 0 {
            let (m0, m1) = (t0 + step * head as f64, t1 - step * tail as f64);
            let each = ((m1 - m0) / middle as f64).max(0.0);
            for k in 0..middle {
                let s = m0 + each * k as f64;
                times[from + head + k] = Some((s, s + each.min(STEP * 2.0)));
            }
        }
    }

    let mut lines: Vec<Line> = texts
        .iter()
        .map(|text| Line {
            text: text.clone(),
            units: Vec::new(),
        })
        .collect();
    let mut floor = 0.0f64;
    for (k, unit) in sung_units.into_iter().enumerate() {
        let (start, end) = times[k].unwrap_or((floor, floor + STEP));
        let start = start.max(floor);
        floor = start;
        lines[unit.line].units.push(Unit {
            text: unit.text,
            start,
            end: end.max(start),
            stop: false,
            gap: unit.gap,
        });
    }
    lines.retain(|line| !line.units.is_empty());
    for line in &mut lines {
        if let Some(last) = line.units.last_mut() {
            last.stop = true;
        }
    }
    lines
}

/// A silence this long parts two phrases of a song.
const PHRASE_GAP: f64 = 0.6;
/// What a character of the lyrics that nothing heard answers to, or one
/// heard that the lyrics lack, costs a fit: about the half second it takes
/// to sing one.
const UNHEARD: f64 = 0.6;

/// The longest run two sequences share in order.
fn shared(a: &[String], b: &[String]) -> usize {
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let mut before = vec![0usize; b.len() + 1];
    for x in a {
        let mut row = vec![0usize; b.len() + 1];
        for (j, y) in b.iter().enumerate() {
            row[j + 1] = if x == y { before[j] + 1 } else { before[j + 1].max(row[j]) };
        }
        before = row;
    }
    before[b.len()]
}

/// The lyrics' lines put on the phrases that were sung. A recogniser that
/// mishears a stretch, or drifts across a long silence, leaves `align`
/// with lines squeezed into no time or hung over an interlude; but the
/// singing itself, parted from the music, says where each phrase starts
/// and stops. So the lines are dealt to the phrases in order - a phrase
/// takes one line or several, a line may run over two or three phrases a
/// breath apart, a phrase with no words (a hum, an ad-lib) may take none -
/// choosing the deal in which each phrase holds about as many characters
/// as its length sings and agrees most with what was heard inside it. A
/// line `align` already put inside its phrase keeps its timing; any other
/// is timed again from what was heard in that phrase alone, or, with too
/// little heard there, spread evenly across it for `beats` to set on the
/// syllables.
pub fn settle(lines: &mut [Line], heard: &[Unit], spans: &[(f64, f64)]) {
    // The phrases: spans a breath apart are one.
    let mut phrases: Vec<(f64, f64)> = Vec::new();
    for &(start, end) in spans {
        match phrases.last_mut() {
            Some(last) if start - last.1 < PHRASE_GAP => last.1 = end,
            _ => phrases.push((start, end)),
        }
    }
    phrases.retain(|phrase| phrase.1 - phrase.0 > 0.3);
    let (count, slots) = (lines.len(), phrases.len());
    if count == 0 || slots == 0 {
        return;
    }
    let texts: Vec<Vec<String>> = lines
        .iter()
        .map(|line| line.units.iter().map(|unit| key(&unit.text)).collect())
        .collect();
    let within = |phrase: (f64, f64)| -> Vec<usize> {
        heard
            .iter()
            .enumerate()
            .filter(|(_, unit)| {
                let middle = (unit.start + unit.end) / 2.0;
                middle >= phrase.0 - 0.3 && middle <= phrase.1 + 0.3
            })
            .map(|(index, _)| index)
            .collect()
    };
    let heard_in: Vec<Vec<String>> = phrases
        .iter()
        .map(|&phrase| within(phrase).into_iter().map(|index| key(&heard[index].text)).collect())
        .collect();
    let lengths: Vec<f64> = phrases.iter().map(|phrase| phrase.1 - phrase.0).collect();
    let sung_chars: usize = texts.iter().map(Vec::len).sum();
    if sung_chars == 0 {
        return;
    }
    let rate = sung_chars as f64 / lengths.iter().sum::<f64>();
    // A phrase too short for its characters cannot be; one long for them
    // is a held note, a hum, an echo that never dies away, and costs
    // little.
    let long = |chars: usize, length: f64| {
        let sung = chars.max(1) as f64 / rate;
        if sung > length { 2.0 * length * (sung / length).ln() } else { 0.3 * length * (length / sung).ln() }
    };
    let differ = |sung: &[String], heard: &[String]| {
        UNHEARD * (sung.len() + heard.len() - 2 * shared(sung, heard)) as f64
    };

    // A line of a word or two that was heard nowhere in the song - an "oh"
    // this take leaves out - is not sung: given a phrase it would take the
    // first syllable of the line that is.
    let all_heard: std::collections::HashSet<String> = heard.iter().map(|unit| key(&unit.text)).collect();
    let ghost: Vec<bool> = texts
        .iter()
        .map(|text| text.len() <= 2 && !heard.is_empty() && text.iter().all(|key| !all_heard.contains(key)))
        .collect();

    #[derive(Clone, Copy)]
    enum Deal {
        Skip,
        Unsung,
        Lines(usize),
        Over(usize),
    }
    let at = |line: usize, slot: usize| line * (slots + 1) + slot;
    let mut best = vec![f64::INFINITY; (count + 1) * (slots + 1)];
    let mut how: Vec<Option<Deal>> = vec![None; (count + 1) * (slots + 1)];
    best[at(0, 0)] = 0.0;
    for line in 0..=count {
        for slot in 0..=slots {
            let so_far = best[at(line, slot)];
            if !so_far.is_finite() {
                continue;
            }
            // A word of the lyrics nobody sang takes no phrase.
            if line < count && ghost[line] {
                if so_far < best[at(line + 1, slot)] {
                    best[at(line + 1, slot)] = so_far;
                    how[at(line + 1, slot)] = Some(Deal::Unsung);
                }
                continue;
            }
            if slot == slots {
                continue;
            }
            // The phrase takes no line.
            let cost = so_far + lengths[slot] * 0.4 + 0.5 + UNHEARD * heard_in[slot].len() as f64;
            if cost < best[at(line, slot + 1)] {
                best[at(line, slot + 1)] = cost;
                how[at(line, slot + 1)] = Some(Deal::Skip);
            }
            // It takes the next one, two, ... lines.
            let mut group: Vec<String> = Vec::new();
            for take in 1..=count - line {
                if line + take > count || ghost[line + take - 1] {
                    break;
                }
                group.extend(texts[line + take - 1].iter().cloned());
                let cost = so_far + long(group.len(), lengths[slot]) + differ(&group, &heard_in[slot]);
                if cost < best[at(line + take, slot + 1)] {
                    best[at(line + take, slot + 1)] = cost;
                    how[at(line + take, slot + 1)] = Some(Deal::Lines(take));
                }
            }
            // The next line runs over this phrase and the one or two after.
            if line < count {
                let mut length = lengths[slot];
                let mut over: Vec<String> = heard_in[slot].clone();
                for more in 2..=3 {
                    let last = slot + more - 1;
                    if last >= slots || phrases[last].0 - phrases[last - 1].1 > 2.0 {
                        break;
                    }
                    length += lengths[last];
                    over.extend(heard_in[last].iter().cloned());
                    let cost = so_far + long(texts[line].len(), length) + differ(&texts[line], &over) + 0.3;
                    if cost < best[at(line + 1, slot + more)] {
                        best[at(line + 1, slot + more)] = cost;
                        how[at(line + 1, slot + more)] = Some(Deal::Over(more));
                    }
                }
            }
        }
    }
    if !best[at(count, slots)].is_finite() {
        return;
    }
    // Each deal as (first line, lines, window).
    let mut deals: Vec<(usize, usize, (f64, f64))> = Vec::new();
    let mut unsung: Vec<usize> = Vec::new();
    let (mut line, mut slot) = (count, slots);
    while line > 0 || slot > 0 {
        match how[at(line, slot)] {
            Some(Deal::Skip) => slot -= 1,
            Some(Deal::Unsung) => {
                line -= 1;
                unsung.push(line);
            }
            Some(Deal::Lines(take)) => {
                deals.push((line - take, take, phrases[slot - 1]));
                line -= take;
                slot -= 1;
            }
            Some(Deal::Over(more)) => {
                deals.push((line - 1, 1, (phrases[slot - more].0, phrases[slot - 1].1)));
                line -= 1;
                slot -= more;
            }
            None => return,
        }
    }
    deals.reverse();
    // Only what `align` plainly got wrong is timed again: a line squeezed
    // into no time, or laid mostly over silence - and, since one such line
    // pushes its neighbours off their phrases, the lines beside it that
    // are not on the phrase they were dealt.
    let silent = |at: f64| !phrases.iter().any(|phrase| at >= phrase.0 - 0.3 && at <= phrase.1 + 0.3);
    let broken = |line: &Line| {
        let units = &line.units;
        if units.is_empty() {
            return false;
        }
        let from = units[0].start;
        let to = units[units.len() - 1].end;
        let squeezed = units.len() >= 3 && to - from < 0.12 * units.len() as f64;
        let quiet = units.iter().filter(|unit| silent(unit.start)).count();
        squeezed || quiet * 2 > units.len()
    };
    let off = |group: &[Line], window: (f64, f64)| {
        let ordered = group.windows(2).all(|pair| match (pair[0].units.last(), pair[1].units.first()) {
            (Some(a), Some(b)) => a.start <= b.start,
            _ => true,
        });
        let inside = group.iter().all(|line| {
            line.units.first().is_none_or(|unit| unit.start >= window.0 - 0.5)
                && line.units.last().is_none_or(|unit| unit.end <= window.1 + 0.5)
        });
        !(ordered && inside)
    };
    // A deal the hearing bears out - most of its lines' characters heard
    // inside its phrase - is one to hold a line to.
    let borne_out = |first: usize, take: usize, window: (f64, f64)| {
        let sung: Vec<String> = texts[first..first + take].iter().flatten().cloned().collect();
        let near: Vec<String> = within(window).into_iter().map(|index| key(&heard[index].text)).collect();
        !sung.is_empty() && shared(&sung, &near) * 5 >= sung.len() * 3
    };
    let mut again: Vec<bool> = deals
        .iter()
        .map(|&(first, take, window)| {
            let group = &lines[first..first + take];
            group.iter().any(|line| broken(line)) || (off(group, window) && borne_out(first, take, window))
        })
        .collect();
    loop {
        let mut grew = false;
        for index in 0..deals.len() {
            if again[index] {
                continue;
            }
            let beside = (index > 0 && again[index - 1]) || (index + 1 < deals.len() && again[index + 1]);
            let (first, take, window) = deals[index];
            if beside && off(&lines[first..first + take], window) {
                again[index] = true;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    for (index, &(first, take, window)) in deals.iter().enumerate() {
        if !again[index] {
            continue;
        }
        let inside = |units: &[Unit]| {
            units.first().is_none_or(|unit| unit.start >= window.0 - 0.5)
                && units.last().is_none_or(|unit| unit.end <= window.1 + 0.5)
        };
        let group = &lines[first..first + take];
        let chars: usize = group.iter().map(|line| line.units.len()).sum();
        if chars == 0 {
            continue;
        }
        // Again, from what was heard in this phrase alone, when enough was.
        let near: Vec<Unit> = within(window).into_iter().map(|index| heard[index].clone()).collect();
        if near.len() * 2 >= chars {
            let lyrics = group.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n");
            let timed = align(&lyrics, &near);
            if timed.len() == take && timed.iter().zip(group).all(|(new, old)| new.units.len() == old.units.len()) {
                for (old, new) in lines[first..first + take].iter_mut().zip(timed) {
                    for (unit, timed) in old.units.iter_mut().zip(new.units) {
                        unit.start = timed.start;
                        unit.end = timed.end;
                    }
                }
            }
        }
        // The lines that hold: on the phrase, in order, with time to be
        // sung in. Each run of the others takes the stretch between the
        // lines that hold either side of it, evenly, for `beats` to set on
        // the syllables.
        let group = &lines[first..first + take];
        let mut holds = vec![false; take];
        let mut floor = window.0 - 0.5;
        for (at, line) in group.iter().enumerate() {
            let starts = line.units.first().map_or(floor, |unit| unit.start);
            if !line.units.is_empty() && !broken(line) && inside(&line.units) && starts >= floor {
                holds[at] = true;
                floor = line.units.last().map_or(floor, |unit| unit.start);
            }
        }
        let mut at = 0;
        while at < take {
            if holds[at] {
                at += 1;
                continue;
            }
            let from = at;
            while at < take && !holds[at] {
                at += 1;
            }
            let lo = if from == 0 {
                window.0
            } else {
                lines[first + from - 1].units.last().map_or(window.0, |unit| unit.start + 0.5)
            };
            let hi = if at == take {
                window.1
            } else {
                lines[first + at].units.first().map_or(window.1, |unit| unit.start)
            };
            let run: usize = lines[first + from..first + at].iter().map(|line| line.units.len()).sum();
            let (lo, hi) = if hi - lo >= 0.15 * run as f64 { (lo, hi) } else { (lo.min(hi - 0.15 * run as f64).max(window.0), hi) };
            let each = ((hi - lo) / run.max(1) as f64).max(0.01);
            let mut index = 0;
            for line in &mut lines[first + from..first + at] {
                for unit in &mut line.units {
                    unit.start = lo + each * index as f64;
                    unit.end = unit.start + each * 0.9;
                    index += 1;
                }
            }
        }
    }
    // What was not sung shows for a moment after the line before it.
    unsung.sort_unstable();
    for index in unsung {
        let from = match index.checked_sub(1).and_then(|before| lines[before].units.last()) {
            Some(last) => last.end,
            None => lines[index].units.first().map_or(0.0, |unit| unit.start),
        };
        for (step, unit) in lines[index].units.iter_mut().enumerate() {
            unit.start = from + 0.3 * step as f64;
            unit.end = unit.start + 0.3;
        }
    }
}


/// The rate the sound is heard at.
const RATE: usize = 16_000;
/// A frame of the loudness: 10 ms.
const FRAME: usize = 160;

/// How loud the sound is, a frame every 10 ms, smoothed over three.
pub fn loudness(pcm16k: &[f32]) -> Vec<f32> {
    let frames = pcm16k.len() / FRAME;
    let raw: Vec<f32> = (0..frames)
        .map(|f| {
            let frame = &pcm16k[f * FRAME..(f + 1) * FRAME];
            (frame.iter().map(|s| s * s).sum::<f32>() / FRAME as f32).sqrt()
        })
        .collect();
    let mut loud = raw.clone();
    for f in 1..frames.saturating_sub(1) {
        loud[f] = (raw[f - 1] + raw[f] + raw[f + 1]) / 3.0;
    }
    loud
}

/// The spans sung, in seconds, by the loudness of the singing alone: a
/// frame is sung when it is over a tenth of how loud the song is when
/// loud. A gap under 0.15 s is a consonant, not a silence; a burst under
/// 80 ms is not singing. The syllables inside a span are `onsets`'.
pub fn voiced(pcm16k: &[f32]) -> Vec<(f64, f64)> {
    let loud = loudness(pcm16k);
    let frames = loud.len();
    if frames < 10 {
        return Vec::new();
    }
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let top = sorted[(frames * 95 / 100).min(frames - 1)];
    if top <= 1.0e-4 {
        return Vec::new();
    }
    let floor = top * 0.1;
    let over: Vec<bool> = loud.iter().map(|level| *level > floor).collect();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut open: Option<usize> = None;
    for (f, sung) in over.iter().enumerate() {
        match (open, *sung) {
            (None, true) => open = Some(f),
            (Some(from), false) => {
                spans.push((from, f));
                open = None;
            }
            _ => {}
        }
    }
    if let Some(from) = open {
        spans.push((from, frames));
    }
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.0 - last.1 < 15 => last.1 = span.1,
            _ => merged.push(span),
        }
    }
    let seconds = |f: usize| (f * FRAME) as f64 / RATE as f64;
    merged
        .into_iter()
        .filter(|(from, to)| to - from >= 8)
        .map(|(from, to)| (seconds(from), seconds(to)))
        .collect()
}

/// The lines with each character typed after a space moved to where the
/// singing picks up again after the pause the space stands for: the
/// quietest moment between the character before it and a second past
/// where it was heard, when the singing clearly dips there and rises
/// again, and from it the rise. The characters after it that were said
/// to start before that are pressed in behind it, in order.
pub fn pauses(lines: &mut [Line], loud: &[f32]) {
    let frame = |t: f64| ((t.max(0.0) * RATE as f64) as usize / FRAME).min(loud.len());
    let seconds = |f: usize| (f * FRAME) as f64 / RATE as f64;
    for line in lines.iter_mut() {
        for k in 1..line.units.len() {
            if !line.units[k].gap {
                continue;
            }
            let before = line.units[k - 1].start;
            let heard = line.units[k].start;
            let (from, to) = (frame(before + 0.1), frame(heard + 1.0));
            if to <= from + 5 {
                continue;
            }
            let Some(low) = (from..to).min_by(|a, b| loud[*a].total_cmp(&loud[*b])) else {
                continue;
            };
            let sung_before = loud[frame(before)..low.max(frame(before) + 1)]
                .iter()
                .fold(0.0f32, |a, b| a.max(*b));
            // The pause may be a long one: up to a second and a half on.
            let ahead = (low + 150).min(loud.len());
            let sung_after = loud[low..ahead].iter().fold(0.0f32, |a, b| a.max(*b));
            // A real pause: well under the singing before it, and the
            // singing comes back after.
            if loud[low] > sung_before * 0.6 || sung_after < loud[low] * 1.3 {
                continue;
            }
            let rise = loud[low] + (sung_after - loud[low]) * 0.4;
            let Some(onset) = (low..ahead).find(|f| loud[*f] >= rise) else {
                continue;
            };
            let onset = seconds(onset);
            if onset <= before {
                continue;
            }
            // Those from here on said to start before it are pressed in
            // between it and the next that starts after it.
            let mut end = k + 1;
            while end < line.units.len() && line.units[end].start < onset {
                end += 1;
            }
            let until = line
                .units
                .get(end)
                .map_or(onset + STEP * (end - k) as f64, |unit| unit.start)
                .max(onset);
            let scale = if until > heard && heard < onset {
                (until - onset) / (until - heard)
            } else {
                0.0
            };
            for unit in &mut line.units[k..end] {
                let start = if heard < onset {
                    onset + (unit.start - heard).max(0.0) * scale
                } else if unit.start == heard {
                    onset
                } else {
                    unit.start
                };
                unit.start = start;
                unit.end = unit.end.max(start);
            }
            let previous = &mut line.units[k - 1];
            previous.end = previous.end.min(onset).max(previous.start);
        }
    }
}

/// Where a syllable starts in the singing alone: the loudness dips
/// between two syllables and rises into the next, and that rise is the
/// instant a listener hears it begin. Each as (seconds, how long the
/// silence before it was).
pub fn onsets(loud: &[f32]) -> Vec<(f64, f64)> {
    let n = loud.len();
    if n < 40 {
        return Vec::new();
    }
    let mut sorted = loud.to_vec();
    sorted.sort_by(f32::total_cmp);
    let top = sorted[(n * 95 / 100).min(n - 1)];
    if top <= 1.0e-4 {
        return Vec::new();
    }
    let peak = |range: &[f32]| range.iter().fold(0.0f32, |a, b| a.max(*b));
    let mut found: Vec<(f64, f64)> = Vec::new();
    for f in 15..n - 16 {
        let low = loud[f];
        if loud[f - 3..=f + 3].iter().any(|level| *level < low) {
            continue;
        }
        let before = peak(&loud[f - 15..f]).max(0.05 * top);
        let after = peak(&loud[f + 1..f + 16]);
        // Against the singing around it: a breath in a pause between two
        // loud phrases is not a syllable.
        let around = peak(&loud[f.saturating_sub(200)..(f + 200).min(n)]);
        if low >= 0.7 * before.min(after) || after <= 0.08 * top || after < 0.25 * around {
            continue;
        }
        let rise = low + 0.4 * (after - low);
        let mut at = f;
        while at < f + 16 && loud[at] < rise {
            at += 1;
        }
        // The silence the dip is the bottom of: how long the singing
        // stays under a seventh of its loud level around it.
        let hush = 0.15 * top;
        let (mut from, mut to) = (f, f);
        while from > 0 && loud[from - 1] < hush {
            from -= 1;
        }
        while to + 1 < n && loud[to + 1] < hush {
            to += 1;
        }
        let quiet = if low < hush { to + 1 - from } else { 0 };
        let onset = (at as f64 * 0.01, quiet as f64 * 0.01);
        match found.last_mut() {
            Some(last) if onset.0 - last.0 < 0.07 => {
                if onset.1 > last.1 {
                    *last = onset;
                }
            }
            _ => found.push(onset),
        }
    }
    found
}

/// The lines with each character moved onto the syllable it is: of the
/// syllable starts heard in the singing alone, the ones that fit the
/// characters best taken in order - each character near where whisper put
/// it (a little after: whisper's are early by a tenth of a second or
/// two), the first of a line and one typed after a space on a start that
/// follows a silence, the rest on ones that do not. A character no start
/// fits keeps its place between its neighbours.
pub fn beats(lines: &mut [Line], loud: &[f32]) {
    /// How early whisper's character starts run, measured on a song.
    const EARLY: f64 = 0.12;
    /// What leaving a character where it was costs, in seconds off.
    const LEFT: f64 = 0.35;
    /// The furthest a character is moved.
    const REACH: f64 = 0.6;
    let all = onsets(loud);
    let mut floor = f64::NEG_INFINITY;
    for index in 0..lines.len() {
        let next = lines
            .get(index + 1)
            .and_then(|line| line.units.first())
            .map_or(f64::INFINITY, |unit| unit.start);
        let units = &mut lines[index].units;
        if units.is_empty() {
            continue;
        }
        let lo = (units[0].start - 0.5).max(floor + 0.08);
        let hi = (units[units.len() - 1].start + 0.8).min(next - 0.05);
        let cand: Vec<(f64, f64)> = all
            .iter()
            .copied()
            .filter(|onset| onset.0 >= lo && onset.0 <= hi)
            .collect();
        let (n, m) = (units.len(), cand.len());
        // best[i][j]: the least cost of the first i characters over the
        // first j starts; how[i][j]: 0 the start passed over, 1 the
        // character left, 2 the two matched.
        let width = m + 1;
        let mut best = vec![f64::INFINITY; (n + 1) * width];
        let mut how = vec![0u8; (n + 1) * width];
        for j in 0..=m {
            best[j] = 0.0;
        }
        for i in 1..=n {
            let unit = &units[i - 1];
            let breath = unit.gap || i == 1;
            for j in 0..=m {
                // A line's first character, and one after a typed space,
                // are the surest: they start where a silence ends.
                let mut cost = best[(i - 1) * width + j] + if breath { LEFT * 3.0 } else { LEFT };
                let mut by = 1u8;
                if j > 0 {
                    if best[i * width + j - 1] < cost {
                        cost = best[i * width + j - 1];
                        by = 0;
                    }
                    let (onset, quiet) = cand[j - 1];
                    let off = (onset - (unit.start + EARLY)).abs();
                    // After a pause whisper can be most of a second out:
                    // it puts the next character where the last one ended.
                    if off <= if breath { 1.0 } else { REACH } {
                        let after = quiet >= 0.12;
                        let fit = off
                            + match (breath, after) {
                                // The longer the silence, the surer.
                                (true, true) => -quiet.min(0.45),
                                (true, false) => 0.15,
                                (false, true) => 0.30,
                                (false, false) => 0.0,
                            };
                        let with = best[(i - 1) * width + j - 1] + fit;
                        if with < cost {
                            cost = with;
                            by = 2;
                        }
                    }
                }
                best[i * width + j] = cost;
                how[i * width + j] = by;
            }
        }
        let mut placed: Vec<Option<f64>> = vec![None; n];
        let (mut i, mut j) = (n, m);
        while i > 0 {
            match how[i * width + j] {
                0 => j -= 1,
                1 => i -= 1,
                _ => {
                    placed[i - 1] = Some(cand[j - 1].0);
                    i -= 1;
                    j -= 1;
                }
            }
        }
        // Those left keep their place between the placed either side.
        let heard: Vec<f64> = units.iter().map(|unit| unit.start).collect();
        let mut starts: Vec<f64> = Vec::with_capacity(n);
        for k in 0..n {
            if let Some(at) = placed[k] {
                starts.push(at);
                continue;
            }
            let before = (0..k).rev().find(|q| placed[*q].is_some());
            let after = (k + 1..n).find(|q| placed[*q].is_some());
            let at = match (before, after) {
                (Some(a), Some(b)) => {
                    let (pa, pb) = (placed[a].unwrap_or(heard[a]), placed[b].unwrap_or(heard[b]));
                    let share = if heard[b] > heard[a] {
                        (heard[k] - heard[a]) / (heard[b] - heard[a])
                    } else {
                        0.5
                    };
                    pa + share * (pb - pa)
                }
                (Some(a), None) => placed[a].unwrap_or(heard[a]) + (heard[k] - heard[a]),
                (None, Some(b)) => placed[b].unwrap_or(heard[b]) - (heard[b] - heard[k]),
                (None, None) => heard[k],
            };
            starts.push(at);
        }
        for k in 0..n {
            let start = starts[k].max(floor);
            floor = start;
            units[k].start = start;
        }
        for k in 0..n {
            let until = units.get(k + 1).map_or(f64::INFINITY, |unit| unit.start);
            units[k].end = units[k].end.max(units[k].start + 0.05).min(until.max(units[k].start));
        }
    }
}

/// A silence this long before singing makes its start one to go by.
const QUIET: f64 = 0.25;
/// A character said to start in a silence is moved to the singing that
/// follows, when that comes within this long.
const FORWARD: f64 = 2.5;
/// A character said to start this long after singing began, with none
/// starting at it, began with it.
const BACK: f64 = 0.45;
/// The same for the first character of a line.
const BACK_LEAD: f64 = 1.2;

/// The lines with their characters moved onto where the singing starts,
/// by `spans` - the spans sung, of the singing alone. A character said to
/// start in a silence starts with the singing after it; the first to start
/// a little after singing began, began with it. Nothing else moves, and
/// the order holds.
pub fn snap(lines: &mut [Line], spans: &[(f64, f64)]) {
    if spans.is_empty() {
        return;
    }
    let onsets: Vec<f64> = spans
        .iter()
        .enumerate()
        .filter(|(k, span)| *k == 0 || span.0 - spans[k - 1].1 >= QUIET)
        .map(|(_, span)| span.0)
        .collect();
    let silent = |t: f64| !spans.iter().any(|(from, to)| t >= *from - 0.02 && t < *to);
    let mut starts: Vec<f64> = lines
        .iter()
        .flat_map(|line| line.units.iter().map(|unit| unit.start))
        .collect();
    let leads: Vec<bool> = lines
        .iter()
        .flat_map(|line| (0..line.units.len()).map(|at| at == 0))
        .collect();
    let n = starts.len();
    // Out of the silences, forward: those said to start in one silence
    // keep their order and their share of the time, pressed into what is
    // left between the singing's start and the next character after it.
    let mut k = 0;
    while k < n {
        let t = starts[k];
        let onset = spans.iter().map(|span| span.0).find(|from| *from > t);
        let (true, Some(onset)) = (silent(t), onset) else {
            k += 1;
            continue;
        };
        let mut end = k + 1;
        while end < n && starts[end] < onset {
            end += 1;
        }
        if onset - t <= FORWARD {
            let until = starts
                .get(end)
                .copied()
                .unwrap_or(onset + STEP * (end - k) as f64)
                .max(onset);
            let scale = if until > t { (until - onset) / (until - t) } else { 0.0 };
            for start in &mut starts[k..end] {
                *start = onset + (*start - t) * scale;
            }
        }
        k = end;
    }
    // Back onto a start nothing begins at.
    for onset in &onsets {
        if starts.iter().any(|t| (t - onset).abs() <= 0.05) {
            continue;
        }
        // A line's first character has nothing before it to have been
        // sung there instead: it reaches further back.
        if let Some(k) = starts.iter().position(|t| *t > *onset)
            && starts[k] - onset <= if leads[k] { BACK_LEAD } else { BACK }
        {
            starts[k] = *onset;
        }
    }
    let mut floor = 0.0f64;
    for start in &mut starts {
        *start = start.max(floor);
        floor = *start;
    }
    let mut k = 0;
    for line in lines.iter_mut() {
        let last = line.units.len().saturating_sub(1);
        for (at, unit) in line.units.iter_mut().enumerate() {
            unit.start = starts[k];
            let next = starts.get(k + 1).copied().unwrap_or(f64::INFINITY);
            let mut end = unit.end.max(unit.start + 0.05);
            if at == last {
                // A line's last note is held as long as it is sung.
                let held = spans
                    .iter()
                    .find(|(from, to)| unit.start >= *from - 0.02 && unit.start < *to)
                    .map_or(end, |span| span.1);
                end = end.max(held);
            }
            unit.end = end.min(next.max(unit.start));
            k += 1;
        }
    }
}

/// The lines with a space between two Chinese characters kept only where
/// the singer pauses: lyrics are often typed with spaces that are not sung
/// ("誰 能夠一生相擁"), and a gap on screen where the voice runs on reads
/// as a mistake. By `spans` - the spans sung, of the singing alone - two
/// characters in one span are sung together; without them, by the time
/// between the two.
pub fn close_up(lines: &mut [Line], spans: Option<&[(f64, f64)]>) {
    for line in lines.iter_mut() {
        let chars: Vec<char> = line.text.chars().collect();
        let mut text = String::with_capacity(line.text.len());
        // The unit each sung character belongs to, counted as they come.
        let mut unit = 0usize;
        let mut inside = 0usize;
        let mut at = 0usize;
        while at < chars.len() {
            let c = chars[at];
            if !c.is_whitespace() {
                text.push(c);
                if c.is_alphanumeric() || c == '\'' || c == '’' {
                    inside += 1;
                    let len = line
                        .units
                        .get(unit)
                        .map_or(1, |u| sung(&u.text).chars().count().max(1));
                    if inside >= len {
                        unit += 1;
                        inside = 0;
                    }
                }
                at += 1;
                continue;
            }
            let mut end = at;
            while end < chars.len() && chars[end].is_whitespace() {
                end += 1;
            }
            let before = text.chars().last();
            let after = chars.get(end).copied();
            let chinese = before.is_some_and(is_cjk) && after.is_some_and(is_cjk);
            let paused = match (unit.checked_sub(1).and_then(|k| line.units.get(k)), line.units.get(unit)) {
                (Some(last), Some(next)) if inside == 0 => match spans {
                    Some(spans) => !spans.iter().any(|(from, to)| {
                        last.start >= *from - 0.02 && last.start < *to && next.start < *to
                    }),
                    None => next.start - last.end >= 0.3,
                },
                _ => true,
            };
            if !chinese || paused {
                text.push(' ');
            }
            at = end;
        }
        line.text = text;
    }
}

/// The lines as captions: each up a moment before it is sung and a moment
/// after, where the lines either side leave room, its units its words.
pub fn segments(lines: Vec<Line>) -> Vec<Segment> {
    let spans: Vec<(f64, f64)> = lines
        .iter()
        .map(|line| {
            let first = line.units.first().map_or(0.0, |unit| unit.start);
            let last = line.units.last().map_or(first, |unit| unit.end.max(unit.start));
            (first, last.max(first))
        })
        .collect();
    let mut out: Vec<Segment> = Vec::with_capacity(lines.len());
    for (index, line) in lines.into_iter().enumerate() {
        let (first, last) = spans[index];
        let floor = out.last().map_or(0.0, |before: &Segment| before.end);
        let start = (first - LEAD).max(floor).min(first).max(0.0);
        let ceiling = spans
            .get(index + 1)
            .map_or(f64::INFINITY, |next| (next.0 - LEAD).max(last));
        let end = (last + HOLD).min(ceiling).max(start + 0.2);
        out.push(Segment {
            start,
            end,
            text: line.text,
            words: line
                .units
                .into_iter()
                .map(|unit| Word {
                    start: unit.start.clamp(start, end),
                    end: unit.end.clamp(start, end),
                    text: unit.text,
                    confidence: 1.0,
                    keyword: false,
                })
                .collect(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(text: &str, from: f64, each: f64) -> Vec<Unit> {
        text.chars()
            .enumerate()
            .map(|(k, c)| Unit {
                text: c.to_string(),
                start: from + each * k as f64,
                end: from + each * (k + 1) as f64,
                stop: false,
                gap: false,
            })
            .collect()
    }

    #[test]
    fn lyrics_take_the_times_of_what_was_heard_even_misheard() {
        // 心 heard as 新 (the same sound), 痛 not heard at all.
        let mut said = heard("我的新好", 10.0, 0.5);
        said.extend(heard("你在哪裡", 20.0, 0.5));
        let lines = align("我的心好痛\n你在哪裡", &said);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "我的心好痛");
        let starts: Vec<f64> = lines[0].units.iter().map(|u| u.start).collect();
        assert_eq!(&starts[..4], &[10.0, 10.5, 11.0, 11.5]);
        // 痛 follows its line, not the gap's far side.
        assert!(starts[4] >= 12.0 && starts[4] < 13.0, "{starts:?}");
        assert_eq!(lines[1].units[0].start, 20.0);
    }

    #[test]
    fn a_line_not_heard_sits_between_its_neighbours() {
        let mut said = heard("第一句", 5.0, 0.4);
        said.extend(heard("第三句", 15.0, 0.4));
        let lines = align("第一句\n中間這行\n第三句", &said);
        assert_eq!(lines.len(), 3);
        let middle = &lines[1].units;
        assert!(middle[0].start >= 6.2 && middle[3].start <= 15.0);
        assert!(middle.windows(2).all(|p| p[0].start <= p[1].start));
    }

    #[test]
    fn timed_lyric_tags_and_credits_are_left_out() {
        let lines = lyric_lines("作詞：某人\n[00:12.30]第一句歌詞\n\n[00:15.00] 第二句");
        assert_eq!(lines, vec!["第一句歌詞", "第二句"]);
    }

    #[test]
    fn heard_lines_break_where_the_singer_stops() {
        let mut said = heard("一生與你擦肩而過", 3.0, 0.4);
        said.last_mut().unwrap().stop = true;
        said.extend(heard("情它總是讓人痛", 8.0, 0.4));
        let lines = phrases(said);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, vec!["一生與你擦肩而過", "情它總是讓人痛"]);
    }

    #[test]
    fn a_long_line_is_cut_between_words() {
        let said = heard("我不知道這個軟體的資訊到底在哪裡可以找到", 0.0, 0.3);
        let lines = phrases(said);
        assert!(lines.len() >= 2);
        assert!(lines.iter().all(|line| wide(&line.text) <= LINE_CHARS + 2));
        let all: String = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(all, "我不知道這個軟體的資訊到底在哪裡可以找到");
    }

    #[test]
    fn a_start_in_silence_moves_to_the_singing() {
        let mut lines = vec![Line {
            text: "你好嗎".into(),
            units: heard("你好嗎", 9.2, 0.5),
        }];
        // Singing from 10.0; the first character was said to start at 9.2.
        snap(&mut lines, &[(2.0, 5.0), (10.0, 12.0)]);
        assert_eq!(lines[0].units[0].start, 10.0);
        assert!(lines[0].units[1].start >= 10.0);
    }

    #[test]
    fn a_late_start_moves_back_to_the_singing() {
        let mut lines = vec![Line {
            text: "你好嗎".into(),
            units: heard("你好嗎", 10.3, 0.5),
        }];
        snap(&mut lines, &[(2.0, 5.0), (10.0, 12.0)]);
        assert_eq!(lines[0].units[0].start, 10.0);
        assert_eq!(lines[0].units[1].start, 10.8);
    }

    #[test]
    fn a_line_comes_up_before_it_is_sung_and_never_over_the_next() {
        let lines = vec![
            Line { text: "你好".into(), units: heard("你好", 5.0, 0.5) },
            Line { text: "再見".into(), units: heard("再見", 6.1, 0.5) },
        ];
        let out = segments(lines);
        assert!((out[0].start - 4.4).abs() < 1e-9);
        assert!(out[0].end <= out[1].start);
        assert!(out[1].start <= 6.1);
        assert_eq!(out[0].words[0].start, 5.0);
    }

    #[test]
    fn a_character_after_a_typed_space_waits_for_the_singing_to_resume() {
        // Sung 10.0-10.5, a pause, sung again from 11.2; the characters
        // were heard evenly from 10.0, 0.3 s each.
        let mut loud = vec![0.01f32; 2000];
        for level in &mut loud[1000..1050] {
            *level = 0.5;
        }
        for level in &mut loud[1120..1400] {
            *level = 0.5;
        }
        let mut units = heard("誰能夠一生", 10.0, 0.3);
        units[1].gap = true;
        let mut lines = vec![Line { text: "誰 能夠一生".into(), units }];
        pauses(&mut lines, &loud);
        let starts: Vec<f64> = lines[0].units.iter().map(|u| u.start).collect();
        assert_eq!(starts[0], 10.0);
        assert!((starts[1] - 11.2).abs() < 0.03, "{starts:?}");
        assert!(starts.windows(2).all(|p| p[0] <= p[1]), "{starts:?}");
        assert!(starts[4] >= 11.2);
    }

    #[test]
    fn a_typed_space_stays_only_where_the_singer_pauses() {
        let mut units = heard("誰能夠", 10.0, 0.4);
        units.extend(heard("相擁", 13.0, 0.4));
        let mut lines = vec![Line { text: "誰 能夠 相擁".into(), units }];
        // 誰能夠 in one breath, 相擁 after a silence.
        close_up(&mut lines, Some(&[(10.0, 11.3), (13.0, 14.0)]));
        assert_eq!(lines[0].text, "誰能夠 相擁");
    }

    #[test]
    fn singing_is_found_in_the_loudness() {
        let mut pcm = vec![0.0f32; RATE * 3];
        for (i, s) in pcm.iter_mut().enumerate().skip(RATE).take(RATE) {
            *s = (i as f32 * 0.2).sin() * 0.5;
        }
        let spans = voiced(&pcm);
        assert_eq!(spans.len(), 1);
        assert!((spans[0].0 - 1.0).abs() < 0.03 && (spans[0].1 - 2.0).abs() < 0.03);
    }
}

/// Characters a recogniser put on one instant, set apart. Its timing of a
/// run of characters sometimes collapses onto a single moment - the first
/// three of a line, the last four - and nothing sung is simultaneous. Each
/// such run is laid over the stretch it can only have been sung in: from
/// where the phrase starts, or just after the character before it, to the
/// next character timed apart, or the end of the phrase; on the syllables
/// heard in that stretch when there are enough of them, evenly otherwise.
pub fn spread(lines: &mut [Line], spans: &[(f64, f64)], loud: &[f32]) {
    const SAME: f64 = 0.06;
    let syllables: Vec<f64> = onsets(loud).into_iter().map(|(at, _)| at).collect();
    let span_of = |at: f64| spans.iter().copied().find(|span| at >= span.0 - 0.05 && at <= span.1 + 0.05);
    let mut before_line: Option<f64> = None;
    for line in lines.iter_mut() {
        let count = line.units.len();
        let mut from = 0;
        while from < count {
            let mut to = from;
            while to + 1 < count && line.units[to + 1].start - line.units[to].start < SAME {
                to += 1;
            }
            let run = to - from + 1;
            if run < 2 {
                from = to + 1;
                continue;
            }
            let here = line.units[from].start;
            let span = span_of(here);
            // Where the run may start.
            let lo = if from > 0 {
                (line.units[from - 1].start + 0.25).min(here)
            } else {
                match span {
                    Some(span) if before_line.is_none_or(|before| before < span.0) => span.0.min(here),
                    _ => here,
                }
            };
            // Where the character after it starts, or the singing stops.
            let hi = if to + 1 < count {
                line.units[to + 1].start
            } else {
                match span {
                    Some(span) if span.1 > here + 0.1 => span.1,
                    _ => here + 0.3 * run as f64,
                }
            };
            if hi - lo < 0.05 * run as f64 {
                from = to + 1;
                continue;
            }
            let each = (hi - lo) / run as f64;
            let mut starts: Vec<f64> = (0..run).map(|step| lo + each * step as f64).collect();
            // On the syllables in the stretch, when it holds enough: each
            // character on the nearest one still free that leaves the rest
            // theirs.
            let inside: Vec<f64> =
                syllables.iter().copied().filter(|at| *at >= lo - 0.05 && *at < hi - 0.05).collect();
            if inside.len() >= run {
                let mut next = 0;
                for (step, start) in starts.iter_mut().enumerate() {
                    let last = inside.len() - (run - step);
                    let mut pick = next;
                    for index in next..=last {
                        if (inside[index] - *start).abs() < (inside[pick] - *start).abs() {
                            pick = index;
                        }
                    }
                    *start = inside[pick];
                    next = pick + 1;
                }
            }
            for (step, unit) in line.units[from..=to].iter_mut().enumerate() {
                unit.start = starts[step];
                unit.end = if step + 1 < run { starts[step + 1] } else { hi.max(starts[step] + 0.05) };
            }
            if from > 0 && line.units[from - 1].end > starts[0] {
                line.units[from - 1].end = starts[0];
            }
            from = to + 1;
        }
        before_line = line.units.last().map(|unit| unit.start).or(before_line);
    }
}

#[cfg(test)]
mod settle_tests {
    use super::*;

    fn line(text: &str, start: f64, each: f64) -> Line {
        let units = text
            .chars()
            .enumerate()
            .map(|(index, c)| Unit {
                text: c.to_string(),
                start: start + each * index as f64,
                end: start + each * (index + 1) as f64,
                stop: false,
                gap: false,
            })
            .collect();
        Line { text: text.to_owned(), units }
    }

    #[test]
    fn lines_a_bad_hearing_squeezed_land_on_the_phrases_sung() {
        // Three phrases sung; nothing heard; the second and third lines
        // squeezed into the end of the first.
        let mut lines = vec![
            line("如果命運可以訂做", 0.2, 0.45),
            line("就算我以後變囉嗦", 3.9, 0.01),
            line("就算我老了有病痛", 4.0, 0.01),
        ];
        let spans = [(0.0, 4.0), (10.0, 14.0), (20.0, 24.0)];
        settle(&mut lines, &[], &spans);
        assert!(lines[0].units[0].start < 1.0, "the first stays");
        assert!((10.0..11.0).contains(&lines[1].units[0].start), "{:?}", lines[1].units[0]);
        assert!(lines[1].units.last().unwrap().end <= 14.0);
        assert!((20.0..21.0).contains(&lines[2].units[0].start), "{:?}", lines[2].units[0]);
    }

    #[test]
    fn lines_already_on_their_phrases_keep_their_timing() {
        let mut lines = vec![line("如果命運可以訂做", 0.2, 0.45), line("就算我以後變囉嗦", 10.3, 0.4)];
        let before = lines.clone();
        settle(&mut lines, &[], &[(0.0, 4.0), (10.0, 14.0)]);
        assert_eq!(lines, before);
    }

    #[test]
    fn what_was_heard_settles_which_phrase_a_chorus_line_is_in() {
        // Two phrases of one length; by length alone either deal fits.
        // What was heard says the long one holds two lines.
        let heard: Vec<Unit> = line("我想你還是會照顧我到最後隱藏最弱不眠不休", 30.0, 0.6).units;
        let mut lines = vec![
            line("我想你還是會照顧我到最後", 30.0, 0.01),
            line("隱藏最弱不眠不休", 30.2, 0.01),
            line("嘴巴上彼此嫌麻煩", 30.4, 0.01),
        ];
        settle(&mut lines, &heard, &[(30.0, 42.5), (44.0, 48.0)]);
        assert!(lines[1].units[0].start > 35.0 && lines[1].units[0].start < 42.0, "{:?}", lines[1].units[0]);
        assert!(lines[2].units[0].start >= 44.0, "{:?}", lines[2].units[0]);
    }
}
