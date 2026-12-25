// SPDX-License-Identifier: AGPL-3.0-or-later

//! The words a package shows - its name, what it does, its controls'
//! labels and choices - in Traditional Chinese, for this build's interface.
//!
//! A manifest's own words are English. This table gives each its Chinese,
//! word for word as the manifest has it; one it does not list stays as
//! written, so a package of one's own reads as its author wrote it. What a
//! document stores and what the code matches on (ids, keys, categories) is
//! never touched. `CONCAT_EFFECT_WORDS=en` in the environment leaves the
//! manifests as they are.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::manifest::Manifest;

fn table() -> &'static HashMap<&'static str, &'static str> {
    static TABLE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("zh-TW.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .collect()
    })
}

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !cfg!(test) && std::env::var("CONCAT_EFFECT_WORDS").map_or(true, |words| words != "en")
    })
}

fn say(text: &mut String) {
    if let Some(words) = table().get(text.as_str()) {
        *text = (*words).to_owned();
    }
}

/// The manifest with the words it shows in Chinese.
pub(crate) fn spoken(mut manifest: Manifest) -> Manifest {
    if !on() {
        return manifest;
    }
    say(&mut manifest.effect.name);
    say(&mut manifest.effect.description);
    for param in &mut manifest.params {
        say(&mut param.label);
        say(&mut param.group);
        for label in &mut param.labels {
            say(label);
        }
    }
    manifest
}

/// A category or shelf name as shown. What the code matches on stays as
/// the manifests have it; this is for the label alone.
pub fn shown(text: &str) -> String {
    if on() {
        if let Some(words) = table().get(text) {
            return (*words).to_owned();
        }
    }
    text.to_owned()
}
