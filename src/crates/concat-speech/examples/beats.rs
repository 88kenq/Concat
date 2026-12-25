// SPDX-License-Identifier: AGPL-3.0-or-later

//! `song::beats` over lines already timed, against the singing alone:
//! `cargo run -p concat-speech --example beats -- <s16le 16 kHz mono> <lines.json>`.

use concat_speech::song::{Line, Unit, beats, loudness, snap, voiced};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [pcm, lines] = args.as_slice() else {
        return Err("which sound, and which lines?".into());
    };
    let bytes = std::fs::read(pcm).map_err(|e| e.to_string())?;
    let samples: Vec<f32> = bytes
        .chunks_exact(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
        .collect();
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(lines).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut sung: Vec<Line> = json
        .as_array()
        .ok_or("lines")?
        .iter()
        .map(|line| Line {
            text: line["text"].as_str().unwrap_or_default().to_owned(),
            units: line["units"]
                .as_array()
                .map(|units| {
                    units
                        .iter()
                        .map(|u| Unit {
                            text: u["text"].as_str().unwrap_or_default().to_owned(),
                            start: u["start"].as_f64().unwrap_or(0.0),
                            end: u["end"].as_f64().unwrap_or(0.0),
                            stop: false,
                            gap: u["gap"].as_bool().unwrap_or(false),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();
    if std::env::var_os("ONSETS").is_some() {
        for (t, q) in concat_speech::song::onsets(&loudness(&samples)) {
            eprintln!("{t:.2} {q:.2}");
        }
    }
    beats(&mut sung, &loudness(&samples));
    snap(&mut sung, &voiced(&samples));
    for line in &sung {
        let words: Vec<String> = line
            .units
            .iter()
            .map(|u| format!("{}{:.2}", u.text, u.start))
            .collect();
        println!("{}", words.join(" "));
    }
    Ok(())
}
