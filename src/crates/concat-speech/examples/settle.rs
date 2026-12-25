// SPDX-License-Identifier: AGPL-3.0-or-later

//! A song's lines timed from a hearing kept in a file, for trying the
//! timing on a hearing that went wrong: `settle <16 kHz mono s16 wav>
//! <lyrics> <heard: lines of text@seconds ...>`.

use concat_speech::song::{self, Unit};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [wav, lyrics, heard] = args.as_slice() else {
        return Err("which wav, lyrics and hearing?".into());
    };
    let bytes = std::fs::read(wav).map_err(|error| error.to_string())?;
    let samples: Vec<f32> = bytes[44.min(bytes.len())..]
        .chunks_exact(2)
        .map(|pair| f32::from(i16::from_le_bytes([pair[0], pair[1]])) / 32768.0)
        .collect();
    let lyrics = std::fs::read_to_string(lyrics).map_err(|error| error.to_string())?;
    let mut units: Vec<Unit> = Vec::new();
    for word in std::fs::read_to_string(heard).map_err(|error| error.to_string())?.split_whitespace() {
        if let Some((text, at)) = word.rsplit_once('@')
            && let Ok(start) = at.parse::<f64>()
        {
            if let Some(last) = units.last_mut() {
                last.end = last.end.min(start).max(last.start);
            }
            units.push(Unit { text: text.to_owned(), start, end: start + 0.4, stop: false, gap: false });
        }
    }
    let mut sung = song::align(&lyrics, &units);
    let spans = song::voiced(&samples);
    if std::env::var_os("CONCAT_SONG_NO_SETTLE").is_none() {
        song::settle(&mut sung, &units, &spans);
    }
    let loud = song::loudness(&samples);
    song::beats(&mut sung, &loud);
    song::snap(&mut sung, &spans);
    song::spread(&mut sung, &spans, &loud);
    for line in sung {
        let words: Vec<String> = line.units.iter().map(|unit| format!("{}@{:.2}", unit.text, unit.start)).collect();
        println!("{:7.2}  {}\n          {}", line.units.first().map_or(0.0, |unit| unit.start), line.text, words.join(" "));
    }
    Ok(())
}
