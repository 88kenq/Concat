// SPDX-License-Identifier: AGPL-3.0-or-later

//! The KTV object that hops along a caption's words: its pictures, and
//! the path it takes.
//!
//! It is meant to sit in the picture as if it were drawn there, not
//! pasted on: every picture, the built-in ones and one of the person's
//! own, is scaled down smoothly (area-averaged, never nearest), keeps its
//! soft antialiased edge with straight alpha, and is given the same kind
//! of soft shadow a caption's words cast. It is sized off the words it
//! lands on, so it grows and shrinks with them; it moves on a true
//! parabola (constant speed across, gravity up and down), lands on each
//! word on the instant the word is said, gives a little squash as it
//! lands, and fades in and out with its caption.

use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use concat_doc::model::WordBall;

/// The built-in pictures, by name, in the order the picker shows them.
pub const SHAPES: &[&str] = &[
    "ball", "star", "heart", "note", "notes", "smile", "flower", "diamond", "crown", "moon",
    "sun", "snowflake", "paw", "mic", "clover", "sparkle", "bubble", "flame", "bolt", "sakura",
];

/// The pictures' PNGs, in `SHAPES`' order.
const PICTURES: &[&[u8]] = &[
    include_bytes!("../assets/ktv-balls/ball.png"),
    include_bytes!("../assets/ktv-balls/star.png"),
    include_bytes!("../assets/ktv-balls/heart.png"),
    include_bytes!("../assets/ktv-balls/note.png"),
    include_bytes!("../assets/ktv-balls/notes.png"),
    include_bytes!("../assets/ktv-balls/smile.png"),
    include_bytes!("../assets/ktv-balls/flower.png"),
    include_bytes!("../assets/ktv-balls/diamond.png"),
    include_bytes!("../assets/ktv-balls/crown.png"),
    include_bytes!("../assets/ktv-balls/moon.png"),
    include_bytes!("../assets/ktv-balls/sun.png"),
    include_bytes!("../assets/ktv-balls/snowflake.png"),
    include_bytes!("../assets/ktv-balls/paw.png"),
    include_bytes!("../assets/ktv-balls/mic.png"),
    include_bytes!("../assets/ktv-balls/clover.png"),
    include_bytes!("../assets/ktv-balls/sparkle.png"),
    include_bytes!("../assets/ktv-balls/bubble.png"),
    include_bytes!("../assets/ktv-balls/flame.png"),
    include_bytes!("../assets/ktv-balls/bolt.png"),
    include_bytes!("../assets/ktv-balls/sakura.png"),
];

/// A built-in picture's PNG bytes, for a picker's thumbnail.
pub fn picture(shape: &str) -> Option<&'static [u8]> {
    SHAPES
        .iter()
        .position(|name| *name == shape)
        .map(|index| PICTURES[index])
}

/// The side of the square the prepared picture is drawn on.
pub const SIDE: u32 = 320;
/// The side of the box the picture itself is fitted into, centred on the
/// square; the rest is room for its shadow.
pub const ART: u32 = 224;

/// The picture `ball` asks for, prepared once into `dir` and kept there:
/// its own image when that reads as a PNG, else the built-in shape, else
/// the plain ball. The path of a `SIDE` by `SIDE` PNG.
pub fn prepared(dir: &Path, ball: &WordBall) -> Option<PathBuf> {
    let own = ball
        .image
        .as_deref()
        .filter(|path| !path.is_empty())
        .and_then(|path| {
            let bytes = std::fs::read(path).ok()?;
            Some((path.to_owned(), bytes))
        });
    let (source_key, bytes): (String, Vec<u8>) = match own {
        Some((path, bytes)) => (path, bytes),
        None => {
            let shape = if SHAPES.contains(&ball.shape.as_str()) {
                ball.shape.as_str()
            } else {
                "ball"
            };
            (format!("builtin:{shape}"), picture(shape)?.to_vec())
        }
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (2u32, &source_key, bytes.len(), ball.shadow).hash(&mut hasher);
    bytes.hash(&mut hasher);
    let path = dir.join(format!("ktv-ball-{:016x}.png", hasher.finish()));
    if path.is_file() {
        return Some(path);
    }
    let (w, h, rgba) = decode(&bytes).or_else(|| {
        // A picture of one's own that is not a PNG this can read: the
        // ball, rather than nothing.
        decode(picture("ball")?)
    })?;
    let square = compose(w, h, &rgba, ball.shadow);
    std::fs::create_dir_all(dir).ok()?;
    let partial = path.with_extension("part");
    encode(&partial, SIDE, SIDE, &square)?;
    std::fs::rename(&partial, &path).ok()?;
    Some(path)
}

/// A PNG as 8-bit straight RGBA.
fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width, info.height);
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let px = (w * h) as usize;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..px * 4].to_vec(),
        png::ColorType::Rgb => buf[..px * 3]
            .chunks_exact(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf[..px * 2]
            .chunks_exact(2)
            .flat_map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Grayscale => buf[..px].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some((w, h, rgba))
}

fn encode(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Option<()> {
    let file = std::fs::File::create(path).ok()?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(rgba).ok()?;
    writer.finish().ok()
}

/// The picture fitted into the `ART` box at the centre of a `SIDE`
/// square, over a soft shadow when asked: straight RGBA.
fn compose(w: u32, h: u32, rgba: &[u8], shadow: bool) -> Vec<u8> {
    let fit = f64::from(ART) / f64::from(w.max(h));
    let (fw, fh) = (
        ((f64::from(w) * fit).round() as u32).max(1),
        ((f64::from(h) * fit).round() as u32).max(1),
    );
    let small = resample(w, h, rgba, fw, fh);
    let side = SIDE as usize;
    // Premultiplied while it is put together, so edges blend without a
    // dark or light fringe; straight again at the end.
    let mut out = vec![0f32; side * side * 4];
    let (x0, y0) = ((SIDE - fw) / 2, (SIDE - fh) / 2);
    if shadow {
        let mut alpha = vec![0f32; side * side];
        // A little below, the way the captions' own shadow falls.
        let drop = (f64::from(ART) * 0.045).round() as u32;
        for y in 0..fh {
            for x in 0..fw {
                let a = f32::from(small[((y * fw + x) * 4 + 3) as usize]) / 255.0;
                let (sx, sy) = ((x0 + x) as usize, (y0 + y + drop) as usize);
                if sy < side {
                    alpha[sy * side + sx] = a;
                }
            }
        }
        let radius = (f64::from(ART) * 0.05).round() as usize;
        let blurred = blur(&blur(&blur(&alpha, side, radius), side, radius), side, radius);
        for (i, a) in blurred.iter().enumerate() {
            out[i * 4 + 3] = a * 0.5;
        }
    }
    for y in 0..fh {
        for x in 0..fw {
            let s = ((y * fw + x) * 4) as usize;
            let a = f32::from(small[s + 3]) / 255.0;
            if a <= 0.0 {
                continue;
            }
            let d = (((y0 + y) * SIDE + x0 + x) * 4) as usize;
            for c in 0..3 {
                out[d + c] = f32::from(small[s + c]) / 255.0 * a + out[d + c] * (1.0 - a);
            }
            out[d + 3] = a + out[d + 3] * (1.0 - a);
        }
    }
    out.chunks_exact(4)
        .flat_map(|p| {
            let a = p[3];
            if a <= 1.0 / 512.0 {
                return [0, 0, 0, 0];
            }
            let un = |v: f32| ((v / a).clamp(0.0, 1.0) * 255.0).round() as u8;
            [un(p[0]), un(p[1]), un(p[2]), (a.clamp(0.0, 1.0) * 255.0).round() as u8]
        })
        .collect()
}

/// `rgba` from `w` by `h` to `tw` by `th`: each target pixel the
/// area-weighted average of what it covers, in premultiplied alpha, so a
/// large photo comes down without jaggies or coloured fringes. Straight
/// RGBA out.
fn resample(w: u32, h: u32, rgba: &[u8], tw: u32, th: u32) -> Vec<u8> {
    let (sx, sy) = (f64::from(w) / f64::from(tw), f64::from(h) / f64::from(th));
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for ty in 0..th {
        let (fy0, fy1) = (f64::from(ty) * sy, f64::from(ty + 1) * sy);
        for tx in 0..tw {
            let (fx0, fx1) = (f64::from(tx) * sx, f64::from(tx + 1) * sx);
            let mut acc = [0f64; 4];
            let mut area = 0.0;
            let mut y = fy0.floor();
            while y < fy1 {
                let wy = (fy1.min(y + 1.0) - fy0.max(y)).max(0.0);
                let mut x = fx0.floor();
                while x < fx1 {
                    let wx = (fx1.min(x + 1.0) - fx0.max(x)).max(0.0);
                    let (px, py) = ((x as u32).min(w - 1), (y as u32).min(h - 1));
                    let i = ((py * w + px) * 4) as usize;
                    let a = f64::from(rgba[i + 3]) / 255.0;
                    let weight = wx * wy;
                    for c in 0..3 {
                        acc[c] += f64::from(rgba[i + c]) * a * weight;
                    }
                    acc[3] += a * weight;
                    area += weight;
                    x += 1.0;
                }
                y += 1.0;
            }
            let o = ((ty * tw + tx) * 4) as usize;
            if area > 0.0 && acc[3] > 0.0 {
                for c in 0..3 {
                    out[o + c] = (acc[c] / acc[3]).round().clamp(0.0, 255.0) as u8;
                }
                out[o + 3] = (acc[3] / area * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// One pass of a box blur of `radius` across and down a square plane.
fn blur(plane: &[f32], side: usize, radius: usize) -> Vec<f32> {
    if radius == 0 {
        return plane.to_vec();
    }
    let pass = |src: &[f32], across: bool| {
        let mut dst = vec![0f32; src.len()];
        let width = (2 * radius + 1) as f32;
        for line in 0..side {
            let at = |i: usize| if across { line * side + i } else { i * side + line };
            let mut sum = 0f32;
            for i in 0..=radius.min(side - 1) {
                sum += src[at(i)];
            }
            for i in 0..side {
                dst[at(i)] = sum / width;
                if i + radius + 1 < side {
                    sum += src[at(i + radius + 1)];
                }
                if i >= radius {
                    sum -= src[at(i - radius)];
                }
            }
        }
        dst
    };
    pass(&pass(plane, true), false)
}

/// Where the ball rests on one word, as the frame sees it: its centre
/// from the frame's centre in frame pixels, and the word's height in
/// frame pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    /// When the word is said, as a fraction of the caption's length.
    pub said: f64,
    /// The word's centre across, from the frame's centre, in pixels.
    pub x: f64,
    /// The word's centre down, from the frame's centre, in pixels.
    pub y: f64,
    /// The word's height in frame pixels.
    pub tall: f64,
}

/// One key of the ball's path, as `concat_export::ExportKey` takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct PathKey {
    /// "offsetX", "offsetY", "stretchX", "stretchY" or "opacity".
    pub property: &'static str,
    /// Where in the caption, `0..=1`.
    pub at: f64,
    /// The value there.
    pub value: f64,
    /// The timing into it, as a CSS cubic-bezier.
    pub ease: [f64; 4],
}

const LINEAR: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
/// Rising against gravity: fast, then slowing to the top (ease-out quad).
const RISE: [f64; 4] = [0.25, 0.46, 0.45, 0.94];
/// Falling with gravity: slow from the top, then faster (ease-in quad).
const FALL: [f64; 4] = [0.55, 0.085, 0.68, 0.53];
const SETTLE: [f64; 4] = [0.0, 0.0, 0.58, 1.0];

/// The ball's keys over a caption `length` seconds long, landing on each
/// stop as its word is said. `diameter` is the ball's own size in frame
/// pixels and `hop` the highest it jumps, both at a word's height of one;
/// `frame` the frame's size; `opacity` the caption's.
pub fn path(
    stops: &[Stop],
    length: f64,
    size: f64,
    hop: f64,
    frame: (u32, u32),
    opacity: f64,
    fades: (bool, bool),
) -> Vec<PathKey> {
    let mut keys = Vec::new();
    if stops.is_empty() || length <= 0.0 {
        return keys;
    }
    let (fw, fh) = (f64::from(frame.0.max(1)), f64::from(frame.1.max(1)));
    let secs = |s: f64| s / length;
    let push = |keys: &mut Vec<PathKey>, property, at: f64, value, ease| {
        keys.push(PathKey {
            property,
            at: at.clamp(0.0, 1.0),
            value,
            ease,
        });
    };
    // The resting place above a word: its centre, lifted by half the
    // ball and a hair more, so it sits on the letters, never in them.
    let rest = |stop: &Stop| {
        let d = size * stop.tall;
        (stop.x / fw, (stop.y - stop.tall / 2.0 - d / 2.0 - 0.04 * stop.tall) / fh)
    };
    // Squash on landing: wider and shorter for a moment, its foot kept
    // on the word, then round again.
    const SQUASH: f64 = 0.12;
    let land = |keys: &mut Vec<PathKey>, at: f64, stop: &Stop, y: f64| {
        let d = size * stop.tall;
        let foot = SQUASH * d / 2.0 / fh;
        push(keys, "stretchX", at, 1.0 + SQUASH, FALL);
        push(keys, "stretchY", at, 1.0 - SQUASH, FALL);
        push(keys, "offsetY", at, y + foot, FALL);
        let after = at + secs(0.09);
        push(keys, "stretchX", after, 1.0, SETTLE);
        push(keys, "stretchY", after, 1.0, SETTLE);
        push(keys, "offsetY", after, y, SETTLE);
    };

    let first = stops[0];
    let (x0, y0) = rest(&first);
    // In: it drops onto the first word from a hop above, fading in on
    // the way, unless the word is said at once.
    let lead = secs(0.35).min(first.said);
    let start = first.said - lead;
    let high = y0 - hop * first.tall / fh;
    push(&mut keys, "offsetX", 0.0, x0, LINEAR);
    push(&mut keys, "stretchX", 0.0, 1.0, LINEAR);
    push(&mut keys, "stretchY", 0.0, 1.0, LINEAR);
    if lead > 1e-6 {
        push(&mut keys, "offsetY", 0.0, high, LINEAR);
        push(&mut keys, "offsetY", start, high, LINEAR);
        if !fades.0 {
            push(&mut keys, "opacity", 0.0, 0.0, LINEAR);
            push(&mut keys, "opacity", start, 0.0, LINEAR);
            push(&mut keys, "opacity", start + lead * 0.6, opacity, SETTLE);
        }
        land(&mut keys, first.said, &first, y0);
    } else {
        push(&mut keys, "offsetY", 0.0, y0, LINEAR);
    }

    for pair in stops.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let (xa, ya) = rest(&from);
        let (xb, yb) = rest(&to);
        let gap = to.said - from.said;
        if gap <= 1e-6 {
            continue;
        }
        // It waits on the word, then leaves so as to land on the next
        // one as that is said; a hop takes at most half a second.
        let flight = gap.min(secs(0.5)).max(gap.min(secs(0.12)));
        let off = (to.said - flight).max(from.said + secs(0.09).min(gap * 0.3));
        let flight = to.said - off;
        // A short hop is a low one, the way a real ball's would be.
        let height = hop * from.tall.max(to.tall) * (flight / secs(0.4)).clamp(0.3, 1.0) / fh;
        let peak = ya.min(yb) - height;
        push(&mut keys, "offsetX", off, xa, LINEAR);
        push(&mut keys, "offsetY", off, ya, LINEAR);
        push(&mut keys, "offsetX", to.said, xb, LINEAR);
        push(&mut keys, "offsetY", off + flight / 2.0, peak, RISE);
        land(&mut keys, to.said, &to, yb);
    }

    // Out: it fades with the caption's last moment, unless the caption
    // fades out itself.
    if !fades.1 {
        let last = stops[stops.len() - 1].said;
        let out = (1.0 - secs(0.15)).max(last);
        if out < 1.0 {
            push(&mut keys, "opacity", out, opacity, LINEAR);
            push(&mut keys, "opacity", 1.0, 0.0, LINEAR);
        }
    }
    keys.sort_by(|a, b| a.at.total_cmp(&b.at));
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_picture_decodes() {
        for shape in SHAPES {
            let (w, h, _) = decode(picture(shape).unwrap()).unwrap();
            assert_eq!((w, h), (256, 256), "{shape}");
        }
    }

    #[test]
    fn a_prepared_picture_is_square_with_room_for_its_shadow() {
        let (w, h, rgba) = decode(picture("star").unwrap()).unwrap();
        let out = compose(w, h, &rgba, true);
        assert_eq!(out.len(), (SIDE * SIDE * 4) as usize);
        // The corners are clear: nothing is cut at the square's edge.
        assert_eq!(out[3], 0);
    }

    #[test]
    fn the_ball_lands_on_each_word_as_it_is_said() {
        let stops = [
            Stop { said: 0.2, x: -100.0, y: 0.0, tall: 60.0 },
            Stop { said: 0.5, x: 0.0, y: 0.0, tall: 60.0 },
            Stop { said: 0.8, x: 100.0, y: 0.0, tall: 60.0 },
        ];
        let keys = path(&stops, 3.0, 0.42, 0.8, (1920, 1080), 1.0, (false, false));
        for stop in &stops {
            let x = keys
                .iter()
                .filter(|k| k.property == "offsetX" && (k.at - stop.said).abs() < 1e-9)
                .count()
                + keys
                    .iter()
                    .filter(|k| k.property == "offsetX" && k.at <= stop.said)
                    .count();
            assert!(x > 0);
            assert!(keys
                .iter()
                .any(|k| k.property == "stretchY" && (k.at - stop.said).abs() < 1e-9));
        }
        assert!(keys.windows(2).all(|w| w[0].at <= w[1].at));
    }
}
