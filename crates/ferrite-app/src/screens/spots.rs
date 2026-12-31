//! User locations on the activity scanner: list, editor, labels, and the picker.
//! Pages 34 list, 35 editor, 36 labels, 37 picker. Built-in packs stay read-only presets.

use super::sigint::SigScan;
use super::text::TextFor;
use crate::screens::nav::Dest;
use crate::chan::ChannelStore;
use crate::keys::{KeyEvent, Press};
use crate::{App, Screen};
use ferrite_core::keys::Key;
use ferrite_core::spots::{self, LABEL_CAP, USER0};
use ferrite_ui::fonts::{BODY, BODY_B};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

/// List rows: presets, then user locations, then Add.
pub fn list_len() -> u16 {
    let mut n = 0u16;
    for p in 1..=5 {
        if ferrite_core::places::preset_present(p) {
            n += 1;
        }
    }
    n + spots::book().count() as u16 + 1
}

fn preset_at(sel: u16) -> Option<u8> {
    let mut i = 0u16;
    for p in 1..=5 {
        if !ferrite_core::places::preset_present(p) {
            continue;
        }
        if i == sel {
            return Some(p);
        }
        i += 1;
    }
    None
}

fn user_at(sel: u16) -> Option<usize> {
    let mut i = 0u16;
    for p in 1..=5 {
        if ferrite_core::places::preset_present(p) {
            i += 1;
        }
    }
    for (slot, s) in spots::book().spots.iter().enumerate() {
        if !s.used {
            continue;
        }
        if i == sel {
            return Some(slot);
        }
        i += 1;
    }
    None
}

pub fn key(mut s: SigScan, app: &mut App, e: KeyEvent, _store: &impl ChannelStore) -> SigScan {
    if !matches!(e.press, Press::Short | Press::Repeat) {
        return s;
    }
    match e.key {
        Key::Exit => {
            s.page = if s.page == 34 {
                9
            } else if s.page == 37 {
                // Return to the screen that opened the picker.
                if app.lookout_pick_from == 0 { 9 } else { app.lookout_pick_from }
            } else {
                34
            };
            s.sel = 0;
        }
        Key::Up | Key::Down => {
            let n = match s.page {
                34 => list_len(),
                35 => 6,
                36 => spots::book().spots.get(s.profile as usize).map(|x| x.label_n as u16 + 1).unwrap_or(1),
                37 => picker_len(),
                _ => 1,
            };
            if n > 0 {
                s.sel = super::lookout_nav::step_list(s.sel, n, e.key == Key::Down, false);
            }
        }
        Key::Menu if s.page == 34 => {
            if let Some(pack) = preset_at(s.sel) {
                if let Some(slot) = spots::book_mut().copy_preset(pack) {
                    s.profile = slot as u8;
                    s.page = 35;
                    s.sel = 0;
                    app.show_toast(b"Copied", b"edit the copy", false);
                } else if spots::book().dirty {
                    app.show_toast(b"Locations", b"saving", false);
                } else {
                    app.show_toast(b"Locations", b"list is full", false);
                }
            } else if let Some(slot) = user_at(s.sel) {
                s.profile = slot as u8;
                s.page = 35;
                s.sel = 0;
            } else if let Some(slot) = spots::book().free() {
                let b = spots::book_mut();
                b.spots[slot].used = true;
                b.spots[slot].set_name(b"Location");
                b.dirty = true;
                s.profile = slot as u8;
                s.page = 35;
                s.sel = 0;
            } else {
                app.show_toast(b"Locations", b"list is full", false);
            }
        }
        Key::Digit(3) if s.page == 34 => {
            if let Some(slot) = user_at(s.sel) {
                let b = spots::book_mut();
                b.spots[slot] = spots::Spot::EMPTY;
                b.dirty = true;
                if app.prefs.pack == USER0 + slot as u8 {
                    app.prefs.pack = 0;
                    app.prefs.dirty = true;
                }
                s.sel = s.sel.saturating_sub(1);
            }
        }
        Key::Menu if s.page == 35 => match s.sel {
            0 => app.open(Dest::Text(TextFor::SpotName(s.profile))),
            1 => app.open(Dest::Text(TextFor::SpotLat(s.profile))),
            2 => app.open(Dest::Text(TextFor::SpotLon(s.profile))),
            3 => app.open(Dest::Text(TextFor::SpotRadius(s.profile))),
            4 if app.gps_ok => {
                let b = spots::book_mut();
                if let Some(sp) = b.spots.get_mut(s.profile as usize) {
                    sp.lat = app.gps_lat;
                    sp.lon = app.gps_lon;
                    b.dirty = true;
                }
            }
            5 => {
                s.page = 36;
                s.sel = 0;
            }
            _ => {}
        },
        Key::Menu if s.page == 36 => {
            let slot = s.profile;
            let n = spots::book().spots.get(slot as usize).map(|x| x.label_n).unwrap_or(0);
            if s.sel < n as u16 {
                app.open(Dest::Text(TextFor::SpotLabel(slot, s.sel as u8)));
            } else if (n as usize) < LABEL_CAP {
                if spots::label_put(slot as usize, n as usize, spots::Label::EMPTY) {
                    app.open(Dest::Text(TextFor::SpotLabel(slot, n)));
                } else {
                    app.show_toast(b"Locations", b"saving", false);
                }
            }
        }
        Key::Digit(3) if s.page == 36 => {
            let b = spots::book_mut();
            spots::label_drop(s.profile as usize, s.sel as usize);
            let _ = b;
        }
        Key::Menu if s.page == 37 => {
            apply_pick(app, s.sel);
            s.page = 0;
        }
        _ => {}
    }
    s
}

fn picker_len() -> u16 {
    // Off, Auto, All, then each present preset and each user location.
    let mut n = 3u16;
    for p in 1..=5 {
        if ferrite_core::places::preset_present(p) {
            n += 1;
        }
    }
    n + spots::book().count() as u16
}

fn apply_pick(app: &mut App, sel: u16) {
    let b = spots::book_mut();
    match sel {
        0 => {
            b.mode = spots::MODE_OFF;
            app.prefs.pack = 0;
            app.prefs.auto_pack = false;
        }
        1 => {
            b.mode = spots::MODE_AUTO;
            app.prefs.auto_pack = true;
            if app.gps_ok {
                app.prefs.pack = spots::auto_pack(app.gps_lat, app.gps_lon);
            }
        }
        2 => {
            b.mode = spots::MODE_ALL;
            app.prefs.pack = ferrite_core::places::PACK_ALL;
            app.prefs.auto_pack = false;
        }
        _ => {
            b.mode = spots::MODE_MANUAL;
            app.prefs.auto_pack = false;
            app.prefs.pack = pick_pack(sel - 3);
        }
    }
    b.dirty = true;
    app.prefs.dirty = true;
}

fn pick_pack(mut i: u16) -> u8 {
    for p in 1..=5 {
        if !ferrite_core::places::preset_present(p) {
            continue;
        }
        if i == 0 {
            return p;
        }
        i -= 1;
    }
    for (slot, s) in spots::book().spots.iter().enumerate() {
        if !s.used {
            continue;
        }
        if i == 0 {
            return USER0 + slot as u8;
        }
        i -= 1;
    }
    0
}

pub fn draw(app: &App, lcd: &mut impl Panel, s: SigScan) {
    match s.page {
        35 => draw_edit(app, lcd, s),
        36 => draw_labels(lcd, s),
        37 => draw_picker(lcd, s),
        _ => draw_list(lcd, s),
    }
}

fn title(lcd: &mut impl Panel, t: &[u8]) {
    w::field(lcd, 8, W - 16, 24, 48, 44, t, const { &w::st(&BODY_B, TEXT, BG, Align::Left) });
}

fn row(lcd: &mut impl Panel, sel: u16, i: u16, text: &[u8]) {
    row_at(lcd, sel, i, 0, text);
}

fn vis_rows() -> u16 {
    let mut n = 0u16;
    loop {
        let y = 54 + n as i32 * 22;
        if y + 20 > w::HINT_Y {
            return n;
        }
        n += 1;
    }
}

fn row_at(lcd: &mut impl Panel, sel: u16, i: u16, first: u16, text: &[u8]) {
    if i < first {
        return;
    }
    let y = 54 + (i - first) as i32 * 22;
    if y + 20 > w::HINT_Y {
        return;
    }
    let (fg, bg) = super::lookout_nav::pick_colors(i == sel);
    w::field(lcd, 8, W - 16, y, y + 20, y + 16, text, &w::st(&BODY, fg, bg, Align::Left));
}

fn draw_list(lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Locations");
    let first = super::lookout_nav::window_start(s.sel, list_len(), vis_rows());
    let mut i = 0u16;
    for p in 1..=5 {
        if !ferrite_core::places::preset_present(p) {
            continue;
        }
        let mut line = Buf::<22>::new();
        let _ = uwrite!(line, "{} *", ferrite_core::places::pack_name(p));
        row_at(lcd, s.sel, i, first, line.as_bytes());
        i += 1;
    }
    for sp in spots::book().spots.iter().filter(|s| s.used) {
        row_at(lcd, s.sel, i, first, sp.name());
        i += 1;
    }
    row_at(lcd, s.sel, i, first, b"Add location");
    w::field(lcd, 8, W - 16, w::HINT_Y - 20, w::HINT_Y, w::HINT_Y - 4, b"* preset  OK copy/edit  3 del", const { &w::st(&BODY, SUB, BG, Align::Left) });
}

fn draw_edit(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Edit location");
    let Some(sp) = spots::book().spots.get(s.profile as usize).filter(|x| x.used) else {
        return;
    };
    row(lcd, s.sel, 0, sp.name());
    let mut lat = Buf::<22>::new();
    let _ = uwrite!(lat, "Lat ");
    push_deg(&mut lat, sp.lat);
    row(lcd, s.sel, 1, lat.as_bytes());
    let mut lon = Buf::<22>::new();
    let _ = uwrite!(lon, "Lon ");
    push_deg(&mut lon, sp.lon);
    row(lcd, s.sel, 2, lon.as_bytes());
    let mut rad = Buf::<22>::new();
    let _ = uwrite!(rad, "Radius {} m", sp.radius_m);
    row(lcd, s.sel, 3, rad.as_bytes());
    row(lcd, s.sel, 4, if app.gps_ok { b"Use current GPS" } else { b"GPS: no fix" });
    let mut labs = Buf::<22>::new();
    let _ = uwrite!(labs, "Labels {}", sp.label_n);
    row(lcd, s.sel, 5, labs.as_bytes());
}

fn draw_labels(lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Labels");
    let Some(sp) = spots::book().spots.get(s.profile as usize) else {
        return;
    };
    let n = sp.label_n as u16 + 1;
    let first = super::lookout_nav::window_start(s.sel, n, vis_rows());
    for i in 0..sp.label_n as u16 {
        let lab = spots::label_get(s.profile as usize, i as usize);
        let mut line = Buf::<16>::new();
        push_freq(&mut line, lab.freq);
        line.push(lab.text());
        row_at(lcd, s.sel, i, first, line.as_bytes());
    }
    row_at(lcd, s.sel, sp.label_n as u16, first, b"Add label");
}

fn draw_picker(lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Label picker");
    let first = super::lookout_nav::window_start(s.sel, picker_len(), vis_rows());
    row_at(lcd, s.sel, 0, first, b"Manual: off");
    row_at(lcd, s.sel, 1, first, b"Auto nearest");
    row_at(lcd, s.sel, 2, first, b"All");
    let mut i = 3u16;
    for p in 1..=5 {
        if ferrite_core::places::preset_present(p) {
            row_at(lcd, s.sel, i, first, ferrite_core::places::pack_name(p).as_bytes());
            i += 1;
        }
    }
    for sp in spots::book().spots.iter().filter(|s| s.used) {
        row_at(lcd, s.sel, i, first, sp.name());
        i += 1;
    }
}

/// Apply typed text. Returns false when the text is not a coordinate or a frequency.
pub fn typed(app: &mut App, to: TextFor, text: &[u8]) -> bool {
    let b = spots::book_mut();
    match to {
        TextFor::SpotName(i) => {
            if let Some(sp) = b.spots.get_mut(i as usize).filter(|s| s.used) {
                sp.set_name(text);
                b.dirty = true;
            }
        }
        TextFor::SpotLat(i) | TextFor::SpotLon(i) => {
            let Some(v) = parse_deg(text) else {
                app.show_toast(b"Location", b"like 35.86000", false);
                return false;
            };
            if let Some(sp) = b.spots.get_mut(i as usize) {
                if matches!(to, TextFor::SpotLat(_)) {
                    sp.lat = v;
                } else {
                    sp.lon = v;
                }
                b.dirty = true;
            }
        }
        TextFor::SpotRadius(i) => {
            let Some(m) = parse_u32(text) else {
                app.show_toast(b"Location", b"metres", false);
                return false;
            };
            if let Some(sp) = b.spots.get_mut(i as usize) {
                sp.radius_m = m.clamp(500, 200_000);
                b.dirty = true;
            }
        }
        TextFor::SpotLabel(slot, idx) => {
            // Text is "146.520 NAME" or just the name when the frequency is already set.
            let nlab = spots::book().spots.get(slot as usize).map(|sp| sp.label_n).unwrap_or(0);
            if (idx as usize) < nlab as usize {
                let mut lab = spots::label_get(slot as usize, idx as usize);
                let (freq, name) = split_label(text, lab.freq);
                if freq == 0 {
                    app.show_toast(b"Label", b"freq then name", false);
                    return false;
                }
                lab.freq = freq;
                lab.text = [0; 16];
                let n = name.len().min(16);
                lab.text[..n].copy_from_slice(&name[..n]);
                lab.n = n as u8;
                if !spots::label_put(slot as usize, idx as usize, lab) {
                    app.show_toast(b"Locations", b"saving", false);
                    return false;
                }
            }
        }
        _ => {}
    }
    let _ = app;
    true
}

fn push_freq(out: &mut Buf<16>, freq: u32) {
    let _ = uwrite!(out, "{}", freq / 100_000);
    out.push(b".");
    let khz = (freq / 100) % 1000;
    let _ = uwrite!(out, "{}", khz / 100);
    let _ = uwrite!(out, "{}", (khz / 10) % 10);
    let _ = uwrite!(out, "{}", khz % 10);
    out.push(b" ");
}

fn push_deg(out: &mut Buf<22>, v: i32) {
    let neg = v < 0;
    let a = v.unsigned_abs();
    if neg {
        out.push(b"-");
    }
    let _ = uwrite!(out, "{}", a / 10_000_000);
    out.push(b".");
    let frac = a % 10_000_000 / 100;
    let _ = uwrite!(out, "{}", frac / 10000 % 10);
    let _ = uwrite!(out, "{}", frac / 1000 % 10);
    let _ = uwrite!(out, "{}", frac / 100 % 10);
    let _ = uwrite!(out, "{}", frac / 10 % 10);
    let _ = uwrite!(out, "{}", frac % 10);
}

fn split_label(text: &[u8], old: u32) -> (u32, &[u8]) {
    let Some(sp) = text.iter().position(|&c| c == b' ') else {
        return (old, text);
    };
    (parse_freq(&text[..sp]).unwrap_or(0), &text[sp + 1..])
}

fn parse_freq(s: &[u8]) -> Option<u32> {
    let dot = s.iter().position(|&c| c == b'.')?;
    let mhz = parse_u32(&s[..dot])?;
    let mut frac = 0u32;
    let mut scale = 100_000u32;
    for &c in &s[dot + 1..] {
        if !c.is_ascii_digit() || scale < 10 {
            return None;
        }
        scale /= 10;
        frac += (c - b'0') as u32 * scale;
    }
    Some(mhz * 100_000 + frac)
}

fn parse_u32(s: &[u8]) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut n = 0u32;
    for &c in s {
        if !c.is_ascii_digit() {
            return None;
        }
        n = n.checked_mul(10)?.checked_add((c - b'0') as u32)?;
    }
    Some(n)
}

/// Degrees with an optional sign and a decimal point, stored as degrees times 1e7.
fn parse_deg(s: &[u8]) -> Option<i32> {
    let (neg, s) = match s.first() {
        Some(b'-') => (true, &s[1..]),
        _ => (false, s),
    };
    let (whole, frac) = match s.iter().position(|&c| c == b'.') {
        Some(i) => (&s[..i], &s[i + 1..]),
        None => (s, &[][..]),
    };
    let mut v = parse_u32(whole)? as i64 * 10_000_000;
    let mut scale = 1_000_000i64;
    for &c in frac.iter().take(7) {
        if !c.is_ascii_digit() {
            return None;
        }
        v += (c - b'0') as i64 * scale;
        scale /= 10;
    }
    let v = if neg { -v } else { v };
    i32::try_from(v).ok()
}

pub fn current(to: TextFor) -> Buf<16> {
    let b = spots::book();
    match to {
        TextFor::SpotName(i) => b.spots.get(i as usize).map(|s| Buf::from(s.name())).unwrap_or_default(),
        TextFor::SpotLabel(slot, idx) => {
            let mut out = Buf::new();
            let lab = spots::label_get(slot as usize, idx as usize);
            if lab.freq != 0 || lab.n != 0 {
                push_freq(&mut out, lab.freq);
                out.push(lab.text());
            }
            out
        }
        TextFor::SpotLat(i) | TextFor::SpotLon(i) | TextFor::SpotRadius(i) => {
            let mut out = Buf::new();
            if let Some(sp) = b.spots.get(i as usize) {
                let v = if matches!(to, TextFor::SpotLat(_)) {
                    sp.lat
                } else if matches!(to, TextFor::SpotLon(_)) {
                    sp.lon
                } else {
                    let _ = uwrite!(out, "{}", sp.radius_m);
                    return out;
                };
                let neg = v < 0;
                let a = v.unsigned_abs();
                if neg {
                    out.push(b"-");
                }
                let _ = uwrite!(out, "{}", a / 10_000_000);
                out.push(b".");
                let frac = (a / 100) % 100_000;
                let _ = uwrite!(out, "{}", frac / 10000);
                let _ = uwrite!(out, "{}", (frac / 1000) % 10);
                let _ = uwrite!(out, "{}", (frac / 100) % 10);
                let _ = uwrite!(out, "{}", (frac / 10) % 10);
                let _ = uwrite!(out, "{}", frac % 10);
            }
            out
        }
        _ => Buf::new(),
    }
}

pub fn back_to_editor(app: &mut App) {
    if let Screen::ScanSig(mut s) = app.screen() {
        s.page = 35;
        app.screen = Screen::ScanSig(s);
    }
}
