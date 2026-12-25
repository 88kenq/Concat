// SPDX-License-Identifier: AGPL-3.0-or-later

//! Prints every built-in package's name and its controls, as shown.

fn main() {
    for id in ["concat.adjust", "concat.remove-watermark", "concat.displace", "concat.vignette"] {
        let Some(package) = concat_effects::catalogue::Catalogue::builtin().get(id) else {
            continue;
        };
        let manifest = &package.manifest;
        println!("{} · {}", manifest.effect.name, manifest.effect.description);
        for param in &manifest.params {
            println!("    [{}] {} {:?}", param.group, param.label, param.labels);
        }
    }
}
