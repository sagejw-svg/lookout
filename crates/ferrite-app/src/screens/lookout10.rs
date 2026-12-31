//! Lookout v10.2 tools: calling list, slot C, erase, antenna compare, quiet simplex, reverse check.
//! Receive only. The scanner never keys from these pages.

use super::sigint::{self, SigScan};
use crate::chan::{Channel, ChannelStore, FLAG_RX_ONLY, CALLING as CALLING_ZONE};
use crate::slot::DEFAULT_CFG;
use crate::{App, Screen};
use ferrite_core::freq::{mhz, Freq10};
use ferrite_core::keys::Key;
use ferrite_core::msg::{LiveAll, RadioCmd};
use ferrite_core::spots;
use ferrite_ui::fonts::{BODY, BODY_B};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

pub const CALLING: u8 = 52;
pub const SLOT_C: u8 = 53;
pub const ERASE: u8 = 54;
pub const ANTENNA: u8 = 55;
pub const QUIET: u8 = 56;
pub const REVERSE: u8 = 57;

/// Calling and simplex channels. The last four are receive only.
const CALLING_HZ: [Freq10; 23] = [
    mhz(146) + 52_000,
    mhz(146) + 55_000,
    mhz(146) + 55_500,
    mhz(146) + 58_000,
    mhz(147) + 42_000,
    mhz(147) + 43_500,
    mhz(147) + 45_000,
    mhz(147) + 46_500,
    mhz(147) + 48_000,
    mhz(147) + 49_500,
    mhz(147) + 51_000,
    mhz(147) + 52_500,
    mhz(147) + 54_000,
    mhz(147) + 55_500,
    mhz(223) + 50_000,
    mhz(446),
    mhz(446) + 50_000,
    mhz(445) + 95_000,
    mhz(52) + 52_500,
    mhz(144) + 39_000,
    mhz(145) + 80_000,
    mhz(145) + 82_500,
    mhz(437) + 80_000,
];

/// Simplex channels the quiet finder walks. Data channels stay off this list.
const SIMPLEX_HZ: [Freq10; 19] = [
    mhz(146) + 52_000,
    mhz(146) + 55_000,
    mhz(146) + 55_500,
    mhz(146) + 58_000,
    mhz(147) + 42_000,
    mhz(147) + 43_500,
    mhz(147) + 45_000,
    mhz(147) + 46_500,
    mhz(147) + 48_000,
    mhz(147) + 49_500,
    mhz(147) + 51_000,
    mhz(147) + 52_500,
    mhz(147) + 54_000,
    mhz(147) + 55_500,
    mhz(223) + 50_000,
    mhz(446),
    mhz(446) + 50_000,
    mhz(445) + 95_000,
    mhz(52) + 52_500,
];

const APRS_HZ: Freq10 = mhz(144) + 39_000;
const QUIET_DBM: i16 = -110;
const DWELL_MS: u32 = 350;

pub fn is_page(page: u8) -> bool {
    (CALLING..=REVERSE).contains(&page)
}

/// Calling-list receive-only frequencies refuse transmit on the VFO too.
pub fn calling_rx_only(f: Freq10) -> bool {
    CALLING_HZ[19..].iter().any(|&hz| hz.abs_diff(f) <= 50)
}

/// How many channels the built-in Calling zone holds.
pub fn calling_len() -> u16 {
    CALLING_HZ.len() as u16
}

/// Channel `i` of the built-in Calling zone. Numbers are the row, not a stored channel.
pub fn calling_channel(i: u16) -> Option<Channel> {
    let f = *CALLING_HZ.get(i as usize)?;
    let mut name = [0u8; 16];
    let text = w::freq3(f);
    let b = text.as_bytes();
    let n = b.len().min(16);
    name[..n].copy_from_slice(&b[..n]);
    Some(Channel {
        num: i,
        zone: CALLING_ZONE,
        rx: f,
        name,
        cfg: DEFAULT_CFG,
        flags: if calling_rx_only(f) { FLAG_RX_ONLY } else { 0 },
        tones: 0,
    })
}


pub fn title(page: u8) -> &'static [u8] {
    match page {
        CALLING => b"Calling",
        SLOT_C => b"Slot C",
        ERASE => b"Erase data",
        ANTENNA => b"Antenna A/B",
        QUIET => b"Quiet simplex",
        REVERSE => b"Reverse check",
        _ => b"Lookout",
    }
}

pub fn hints(s: SigScan) -> super::Hints {
    use crate::hints;
    match s.page {
        CALLING => hints!("OK" "Listen", "BACK" "Back"),
        SLOT_C => hints!("OK" "Use", "BACK" "Back"),
        ERASE if s.sel == 1 => hints!("OK" "Erase", "BACK" "Cancel"),
        ERASE => hints!("OK" "Ask", "BACK" "Back"),
        ANTENNA if s.hold == 4 => hints!("OK" "Again", "BACK" "Back"),
        ANTENNA => hints!("OK" "Sample", "BACK" "Back"),
        QUIET if s.paused => hints!("OK" "Listen", "DOWN" "Next", "BACK" "Back"),
        QUIET if s.hold != 0 => hints!("BACK" "Stop"),
        QUIET => hints!("OK" "Start", "BACK" "Back"),
        REVERSE => hints!("BACK" "Back"),
        _ => hints!("BACK" "Back"),
    }
}

pub fn key(mut s: SigScan, app: &mut App, key: Key, _store: &impl ChannelStore) -> SigScan {
    match s.page {
        CALLING => calling_key(app, &mut s, key),
        SLOT_C => slot_c_key(app, &mut s, key),
        ERASE => erase_key(app, &mut s, key),
        ANTENNA => antenna_key(app, &mut s, key),
        QUIET => quiet_key(app, &mut s, key),
        REVERSE => reverse_key(app, &mut s, key),
        _ => {}
    }
    s
}

pub fn tick(mut s: SigScan, app: &mut App, live: &LiveAll) {
    let rssi = live.slots[app.active as usize].rssi_raw;
    if !(s.page == ANTENNA && s.hold == 4) {
        s.rssi = rssi;
    }
    match s.page {
        ANTENNA if matches!(s.hold, 1 | 3) && app.now.wrapping_sub(s.since) >= DWELL_MS => {
            if s.hold == 1 {
                s.floor = rssi;
                s.hold = 2;
            } else {
                s.rssi = rssi;
                s.hold = 4;
            }
        }
        QUIET if s.hold != 0 && !s.paused => quiet_tick(app, &mut s, rssi),
        REVERSE if s.hold == 0 => reverse_start(app, &mut s),
        _ => {}
    }
    app.screen = Screen::ScanSig(s);
}

pub fn draw(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title_bar(lcd, title(s.page));
    match s.page {
        CALLING => draw_calling(lcd, s),
        SLOT_C => draw_slot_c(app, lcd, s),
        ERASE => draw_erase(lcd, s),
        ANTENNA => draw_antenna(lcd, s),
        QUIET => draw_quiet(app, lcd, s),
        REVERSE => draw_reverse(app, lcd, s),
        _ => {}
    }
}

fn calling_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit => back(app, s),
        Key::Down => s.sel = super::lookout_nav::step_list(s.sel, CALLING_HZ.len() as u16, true, false),
        Key::Up => s.sel = super::lookout_nav::step_list(s.sel, CALLING_HZ.len() as u16, false, false),
        Key::Menu => {
            let f = CALLING_HZ[s.sel.min(CALLING_HZ.len() as u16 - 1) as usize];
            listen(app, f);
        }
        _ => {}
    }
}

fn slot_c_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit => back(app, s),
        Key::Down | Key::Up => s.sel = 1 - s.sel.min(1),
        Key::Menu if s.sel == 0 => {
            app.set_pager(false);
            app.set_aprs_select(2);
            let _ = app.set_aprs_freq(APRS_HZ);
            app.show_toast(b"Slot C", b"APRS 144.390", false);
        }
        Key::Menu => {
            app.set_pager(true);
            app.show_toast(b"Slot C", b"POCSAG pager", false);
        }
        _ => {}
    }
}

fn erase_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit => {
            if s.sel == 1 {
                s.sel = 0;
            } else {
                back(app, s);
            }
        }
        Key::Menu if s.sel == 0 => s.sel = 1,
        Key::Menu => {
            erase(app);
            s.sel = 0;
            app.show_toast(b"Lookout data", b"erased", false);
        }
        _ => {}
    }
}

fn antenna_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit => {
            restore(app, s);
            back(app, s);
        }
        Key::Menu if s.hold == 0 => {
            hold_here(app, s);
            s.since = app.now;
            s.hold = 1;
        }
        Key::Menu if s.hold == 2 => {
            s.since = app.now;
            s.hold = 3;
        }
        Key::Menu if s.hold == 4 => {
            s.hold = 0;
            s.floor = 0;
        }
        _ => {}
    }
}

fn quiet_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit => {
            restore(app, s);
            back(app, s);
        }
        Key::Menu if s.paused => listen(app, app.slot(app.active).freq()),
        Key::Menu if s.hold == 0 => {
            hold_here(app, s);
            s.at = 0;
            s.paused = false;
            s.since = 0;
            s.hold = 1;
            tune_quiet(app, 0);
        }
        Key::Down if s.paused => {
            s.paused = false;
            s.at = s.at.saturating_add(1);
            s.since = 0;
            if (s.at as usize) < SIMPLEX_HZ.len() {
                tune_quiet(app, s.at);
            } else {
                s.hold = 0;
                app.show_toast(b"Quiet simplex", b"walk done", false);
            }
        }
        _ => {}
    }
}

fn reverse_key(app: &mut App, s: &mut SigScan, key: Key) {
    if key == Key::Exit {
        restore(app, s);
        back(app, s);
    }
}

fn quiet_tick(app: &mut App, s: &mut SigScan, rssi: i16) {
    if s.since == 0 {
        s.since = app.now;
        return;
    }
    if app.now.wrapping_sub(s.since) < DWELL_MS {
        return;
    }
    if rssi <= QUIET_DBM {
        s.paused = true;
        s.rssi = rssi;
        return;
    }
    s.at = s.at.saturating_add(1);
    s.since = 0;
    if (s.at as usize) < SIMPLEX_HZ.len() {
        tune_quiet(app, s.at);
    } else {
        s.hold = 0;
        app.show_toast(b"Quiet simplex", b"none quiet", false);
    }
}

fn reverse_start(app: &mut App, s: &mut SigScan) {
    let slot = app.active;
    let rx = app.slot(slot).freq();
    let cfg = *app.slot(slot).cfg();
    let input = if cfg.split {
        cfg.offset.max(0) as Freq10
    } else if cfg.offset == 0 {
        0
    } else {
        (rx as i64 + cfg.offset as i64).max(0) as Freq10
    };
    s.jump_back = rx;
    if input == 0 || input == rx {
        s.hold = rx;
        s.close_look = true;
        return;
    }
    s.close_look = false;
    hold_here(app, s);
    s.hold = rx;
    app.set_vfo(slot, input);
}

fn draw_calling(lcd: &mut impl Panel, s: SigScan) {
    let n = CALLING_HZ.len() as u16;
    let first = super::lookout_nav::window_start(s.sel, n, 8);
    for i in 0..8u16 {
        let row = first + i;
        if row >= n {
            break;
        }
        let f = CALLING_HZ[row as usize];
        let mut line = Buf::<28>::new();
        line.push(w::freq3(f).as_bytes());
        if calling_rx_only(f) {
            line.push(b"  RX only");
        }
        let y = 48 + i as i32 * 22;
        let (fg, bg) = super::lookout_nav::pick_colors(row == s.sel);
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, line.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
    }
}

fn draw_slot_c(app: &App, lcd: &mut impl Panel, s: SigScan) {
    let rows: [&[u8]; 2] = [b"APRS 144.390", b"POCSAG pager"];
    for (i, name) in rows.iter().enumerate() {
        let y = 56 + i as i32 * 28;
        let (fg, bg) = super::lookout_nav::pick_colors(i as u16 == s.sel.min(1));
        w::field(lcd, 8, W - 16, y, y + 22, y + 18, name, &w::st(&BODY, fg, bg, Align::Left));
    }
    let now = if app.pager_on() { b"Now: pager" as &[u8] } else { b"Now: APRS" };
    line(lcd, 130, now);
    line(lcd, 156, b"Receive only");
}

fn draw_erase(lcd: &mut impl Panel, s: SigScan) {
    if s.sel == 1 {
        line(lcd, 70, b"Erase logs, labels,");
        line(lcd, 94, b"and skips?");
        line(lcd, 130, b"Callsign stays.");
    } else {
        line(lcd, 70, b"Logs, labels, skips");
        line(lcd, 100, b"OK asks first");
    }
}

fn draw_antenna(lcd: &mut impl Panel, s: SigScan) {
    match s.hold {
        0 => {
            line(lcd, 60, b"Antenna A on.");
            line(lcd, 84, b"OK samples A.");
        }
        1 => line(lcd, 60, b"Sampling A"),
        2 => {
            let mut b = Buf::<24>::new();
            let _ = uwrite!(b, "A  {} dBm", s.floor);
            line(lcd, 60, b.as_bytes());
            line(lcd, 90, b"Switch to B, then OK");
        }
        3 => line(lcd, 60, b"Sampling B"),
        _ => {
            let mut a = Buf::<24>::new();
            let _ = uwrite!(a, "A  {} dBm", s.floor);
            let mut b = Buf::<24>::new();
            let _ = uwrite!(b, "B  {} dBm", s.rssi);
            line(lcd, 56, a.as_bytes());
            line(lcd, 80, b.as_bytes());
            let stronger = if s.rssi > s.floor { b"B stronger".as_slice() } else if s.floor > s.rssi { b"A stronger".as_slice() } else { b"Same".as_slice() };
            line(lcd, 110, stronger);
        }
    }
}

fn draw_quiet(app: &App, lcd: &mut impl Panel, s: SigScan) {
    if s.hold == 0 && !s.paused {
        line(lcd, 60, b"Walks simplex.");
        line(lcd, 84, b"OK starts.");
        return;
    }
    line(lcd, 56, w::freq3(app.slot(app.active).freq()).as_bytes());
    let mut r = Buf::<20>::new();
    let _ = uwrite!(r, "RSSI {}", s.rssi);
    line(lcd, 84, r.as_bytes());
    line(lcd, 112, if s.paused { b"Quiet. OK listens" } else { b"Listening..." });
}

fn draw_reverse(app: &App, lcd: &mut impl Panel, s: SigScan) {
    if s.close_look {
        line(lcd, 70, b"No repeater offset");
        line(lcd, 96, b"Simplex");
        return;
    }
    line(lcd, 56, b"Repeater input");
    line(lcd, 84, w::freq3(app.slot(app.active).freq()).as_bytes());
    let mut o = Buf::<28>::new();
    o.push(b"Output ");
    o.push(w::freq3(s.hold).as_bytes());
    line(lcd, 112, o.as_bytes());
    line(lcd, 140, b"Receive only");
}

fn erase(app: &mut App) {
    app.sigint.clear();
    app.prefs.ignore_clear();
    app.scan_skip_n = 0;
    app.scan_skip = [0; 16];
    for slot in 0..spots::CAP {
        while spots::book().spots.get(slot).is_some_and(|s| s.label_n > 0) {
            spots::label_drop(slot, 0);
        }
    }
}

fn listen(app: &mut App, f: Freq10) {
    app.calling_rx = if calling_rx_only(f) { f } else { 0 };
    app.sigint_hold = None;
    app.sigint_tuned = false;
    app.out.push(RadioCmd::Scan { slot: app.active, on: false });
    app.set_vfo(app.active, f);
    app.go_home();
}

fn hold_here(app: &mut App, s: &mut SigScan) {
    if s.jump_back == 0 {
        s.jump_back = app.slot(app.active).freq();
    }
    app.out.push(RadioCmd::Scan { slot: app.active, on: false });
    app.sigint_tuned = true;
}

fn restore(app: &mut App, s: &mut SigScan) {
    if s.jump_back != 0 {
        app.set_vfo(app.active, s.jump_back);
    }
    s.jump_back = 0;
    app.sigint_tuned = false;
}

fn tune_quiet(app: &mut App, at: u16) {
    if let Some(&f) = SIMPLEX_HZ.get(at as usize) {
        app.set_vfo(app.active, f);
    }
}

fn back(app: &mut App, s: &mut SigScan) {
    sigint::leave(app);
    super::lookout_nav::return_up(app, s, 24);
}

fn title_bar(lcd: &mut impl Panel, text: &[u8]) {
    w::field(lcd, 8, W - 16, 24, 44, 40, text, &w::st(&BODY_B, TEXT, BG, Align::Left));
}

fn line(lcd: &mut impl Panel, y: i32, text: &[u8]) {
    w::field(lcd, 8, W - 16, y, y + 18, y + 14, text, &w::st(&BODY, TEXT, BG, Align::Left));
}

