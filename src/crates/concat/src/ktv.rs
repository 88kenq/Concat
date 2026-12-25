// SPDX-License-Identifier: AGPL-3.0-or-later

//! The captions sheet's KTV object: the picker's pictures and settings,
//! kept in the preferences and set on the captions made next.

use std::path::{Path, PathBuf};

use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel};

use crate::host::Shell;
use crate::prefs::KtvBallPref;
use crate::ui::{App, Editor, KtvBall, MonitorSound, WatermarkBox};

/// How large captions are laid, smallest to largest, as multiples of the
/// style's own size.
pub const TEXTS: [f64; 5] = [0.7, 0.85, 1.0, 1.25, 1.5];

/// The sizes the picker offers, small to large, as shares of a word's
/// height.
const SIZES: [f64; 3] = [0.32, 0.42, 0.56];
/// The hops it offers, low to high.
const HOPS: [f64; 3] = [0.45, 0.8, 1.25];
/// The longest side a picture of one's own is kept at: plenty for a ball
/// a word high, and quick to draw.
const OWN_SIDE: u32 = 512;

fn nearest(value: f64, list: &[f64]) -> i32 {
    list.iter()
        .enumerate()
        .min_by(|a, b| (a.1 - value).abs().total_cmp(&(b.1 - value).abs()))
        .map_or(1, |(index, _)| index as i32)
}

/// A PNG or JPEG as a picture the window can show.
fn image_of(bytes: &[u8]) -> Option<Image> {
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = rgba.dimensions();
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba.as_raw(), w, h);
    Some(Image::from_rgba8(buffer))
}

/// The picker as the preferences have it.
pub fn show(app: &App, pref: Option<&KtvBallPref>) {
    let global = app.global::<KtvBall>();
    let pictures: Vec<Image> = concat_host::ktv_ball::SHAPES
        .iter()
        .map(|shape| {
            concat_host::ktv_ball::picture(shape)
                .and_then(image_of)
                .unwrap_or_default()
        })
        .collect();
    let names: Vec<SharedString> = concat_host::ktv_ball::SHAPES
        .iter()
        .map(|shape| SharedString::from(*shape))
        .collect();
    let count = pictures.len() as i32;
    global.set_pictures(ModelRc::new(VecModel::from(pictures)));
    global.set_names(ModelRc::new(VecModel::from(names)));
    let base = KtvBallPref {
        on: false,
        song: false,
        ..KtvBallPref::default()
    };
    let pref = pref.unwrap_or(&base);
    global.set_on(pref.on);
    let own = pref
        .image
        .as_deref()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| image_of(&bytes));
    global.set_has_own(own.is_some());
    global.set_own(own.clone().unwrap_or_default());
    global.set_picked(if own.is_some() {
        count
    } else {
        concat_host::ktv_ball::SHAPES
            .iter()
            .position(|shape| *shape == pref.shape)
            .map_or(0, |index| index as i32)
    });
    global.set_song(pref.song);
    global.set_text_size(nearest(pref.text, &TEXTS));
    global.set_size(nearest(pref.size, &SIZES));
    global.set_hop(nearest(pref.hop, &HOPS));
}

/// Changes the KTV preference with `change`, saves it, and shows it.
fn change(change: impl FnOnce(&mut KtvBallPref)) {
    Shell::with(|shell, app| {
        let mut studio = shell.studio.borrow_mut();
        let mut pref = studio.prefs.ktv_ball.clone().unwrap_or_default();
        change(&mut pref);
        studio.prefs.ktv_ball = Some(pref);
        studio.prefs.save(&studio.host.dirs);
        show(&app, studio.prefs.ktv_ball.as_ref());
    });
}

/// A picture of one's own made ready for the ball: read (PNG or JPEG),
/// brought down to at most `OWN_SIDE` a side with a smooth filter, and
/// written as a PNG under the app's data, named by its content.
pub fn own_picture(data: &Path, source: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(source).map_err(|error| error.to_string())?;
    let picture = image::load_from_memory(&bytes).map_err(|error| error.to_string())?;
    let picture = if picture.width().max(picture.height()) > OWN_SIDE {
        picture.resize(OWN_SIDE, OWN_SIDE, image::imageops::FilterType::Lanczos3)
    } else {
        picture
    };
    let rgba = picture.to_rgba8();
    let dir = data.join("ktv-pictures");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    let path = dir.join(format!("own-{:016x}.png", hasher.finish()));
    rgba.save_with_format(&path, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(path)
}

/// Wires the picker's callbacks, and shows the preferences once the
/// window is up.
pub fn wire(app: &App) {
    let global = app.global::<KtvBall>();
    global.on_switched(|on| change(|pref| pref.on = on));
    global.on_song_toggled(|on| {
        Shell::with(|shell, app| {
            let mut studio = shell.studio.borrow_mut();
            // The song switch alone does not turn the hopping object on.
            let mut pref = studio.prefs.ktv_ball.clone().unwrap_or(KtvBallPref {
                on: false,
                ..KtvBallPref::default()
            });
            pref.song = on;
            studio.prefs.ktv_ball = Some(pref);
            studio.prefs.save(&studio.host.dirs);
            show(&app, studio.prefs.ktv_ball.as_ref());
        });
    });
    global.on_picked_picture(|index| {
        change(|pref| {
            if let Some(shape) = concat_host::ktv_ball::SHAPES.get(index as usize) {
                pref.on = true;
                pref.shape = (*shape).to_owned();
                pref.image = None;
            }
        });
    });
    global.on_text_size_changed(|index| change(|pref| pref.text = TEXTS[index.clamp(0, 4) as usize]));
    global.on_size_changed(|index| change(|pref| pref.size = SIZES[index.clamp(0, 2) as usize]));
    global.on_hop_changed(|index| change(|pref| pref.hop = HOPS[index.clamp(0, 2) as usize]));
    global.on_choose_own(|| {
        crate::host::pick_files_then(
            crate::i18n::t("ktv.choosePicture"),
            Some((crate::i18n::t("ktv.ownPicture"), &["png", "jpg", "jpeg"])),
            |studio, app, _, paths| {
                let Some(source) = paths.into_iter().next() else {
                    return;
                };
                match own_picture(&studio.host.dirs.data, &source) {
                    Ok(path) => {
                        let mut pref = studio.prefs.ktv_ball.clone().unwrap_or_default();
                        pref.on = true;
                        pref.image = Some(path.to_string_lossy().into_owned());
                        studio.prefs.ktv_ball = Some(pref);
                        studio.prefs.save(&studio.host.dirs);
                        show(app, studio.prefs.ktv_ball.as_ref());
                    }
                    Err(error) => log::warn!("ktv: the picture could not be read: {error}"),
                }
            },
        );
    });
    slint::Timer::single_shot(std::time::Duration::ZERO, || {
        Shell::with(|shell, app| {
            show(&app, shell.studio.borrow().prefs.ktv_ball.as_ref());
        });
    });
}

/// The monitor's volume: the slider and the speaker button by the
/// preview's bar, remembered in the preferences.
pub fn wire_monitor_sound(app: &App) {
    // The Remove Watermark box dragged on the monitor: the same change the
    // inspector's knobs make, through the editor's own callbacks.
    let mark = app.global::<WatermarkBox>();
    let pair = |app: &App, first: (&str, f32), second: (&str, f32)| {
        let mark = app.global::<WatermarkBox>();
        let index = mark.get_index();
        if index < 0 {
            return;
        }
        let editor = app.global::<Editor>();
        editor.invoke_chain_set_param(false, index, first.0.into(), first.1);
        editor.invoke_chain_set_param(false, index, second.0.into(), second.1);
    };
    let weak = app.as_weak();
    mark.on_moved(move |left, top| {
        if let Some(app) = weak.upgrade() {
            pair(&app, ("left", left), ("top", top));
        }
    });
    let weak = app.as_weak();
    mark.on_sized(move |width, height| {
        if let Some(app) = weak.upgrade() {
            pair(&app, ("width", width), ("height", height));
        }
    });
    let weak = app.as_weak();
    mark.on_commit(move || {
        if let Some(app) = weak.upgrade() {
            app.global::<Editor>().invoke_clip_commit();
        }
    });
    let global = app.global::<MonitorSound>();
    global.on_changed(|volume, keep| {
        Shell::with(|shell, _| {
            let mut studio = shell.studio.borrow_mut();
            studio.host.playback.set_volume(volume);
            // Kept when the slider is let go, not on every step of a drag.
            if keep {
                studio.prefs.monitor_volume = Some(volume.clamp(0.0, 1.0));
                studio.prefs.save(&studio.host.dirs);
            }
        });
    });
    slint::Timer::single_shot(std::time::Duration::ZERO, || {
        Shell::with(|shell, app| {
            let studio = shell.studio.borrow();
            let volume = studio.prefs.monitor_volume.unwrap_or(1.0).clamp(0.0, 1.0);
            studio.host.playback.set_volume(volume);
            app.global::<MonitorSound>().set_volume(volume);
        });
    });
}
