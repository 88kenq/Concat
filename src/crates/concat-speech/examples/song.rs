// SPDX-License-Identifier: AGPL-3.0-or-later

//! A song's captions as the app would lay them, printed:
//! `cargo run -p concat-speech --example song -- <app dir> <file> <model>
//! <language> [lyrics file] [isolated]`.

use concat_host::dirs::AppDirs;
use concat_speech::song::SongRequest;
use concat_speech::transcribe::{TranscribeRequest, Transcriber};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, file, model, language, rest @ ..] = args.as_slice() else {
        return Err("which app directory, file, model and language?".into());
    };
    let dirs = AppDirs::under(std::path::Path::new(dir));
    let lyrics = rest
        .first()
        .filter(|path| path.as_str() != "-")
        .map(|path| std::fs::read_to_string(path).map_err(|error| error.to_string()))
        .transpose()?;
    let song = (rest.get(1).map(String::as_str) != Some("speech")).then(|| SongRequest {
        isolated: rest.get(1).map(String::as_str) == Some("isolated"),
        lyrics,
    });
    let request = TranscribeRequest {
        path: file.clone(),
        audio_stream: None,
        source_start: 0.0,
        window: 36_000.0,
        model_id: model.clone(),
        language: Some(language.clone()),
        speech: None,
        song,
    };
    let lines = Transcriber::default()
        .transcribe(&dirs, &request, |_| {})
        .map_err(|error| format!("{error:?}"))?;
    for line in lines {
        println!("{:7.2} - {:7.2}  {}", line.start, line.end, line.text);
        let words: Vec<String> = line
            .words
            .iter()
            .map(|word| format!("{}@{:.2}", word.text, word.start))
            .collect();
        println!("                   {}", words.join(" "));
    }
    Ok(())
}
