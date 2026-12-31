//! Lookout launcher and the v8 tool pages. Receive only.
//!
//! Short BACK on home opens the launcher after home has shown for one second.
//! A running Ferrite scan still claims that key first. Old MENU paths are unchanged.

use super::sigint::{self, SigScan};
use super::Cx;
use crate::chan::ChannelStore;
use crate::screens::nav::Dest;
use crate::{App, Screen};
#[cfg(not(feature = "bench"))]
use ferrite_core::freq::Freq10;
use ferrite_core::keys::Key;
#[cfg(not(feature = "bench"))]
use ferrite_core::lookout8::{self, BINS};
use ferrite_core::msg::LiveAll;
#[cfg(not(feature = "bench"))]
use ferrite_core::msg::RadioCmd;
use ferrite_ui::fonts::{BODY, BODY_B};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

pub const LAUNCH: u8 = 44;
pub const MORE: u8 = 45;
pub const SPECTRUM: u8 = 46;
pub const GEIGER: u8 = 47;
pub const SATS: u8 = 48;
pub const RADAR: u8 = 49;
pub const CW: u8 = 50;
pub const TRAIN: u8 = 51;

/// Koch order, one new letter per lesson.
#[cfg(not(feature = "bench"))]
const KOCH: &[u8] = b"KMRSUAPTLOWI.NJEF0YVG5/Q9ZH38B?427C1D6X";

struct Tile {
    digit: u8,
    name: &'static [u8],
    page: u8,
}

/// Tile 9 is Spectrum so that tool is two presses from home. Hit log stays key 2 on the scan.
/// On More tools, 1-9 open the first nine rows and 0 opens the tenth.
const TILES: [Tile; 10] = [
    Tile { digit: 1, name: b"Busy bands", page: 6 },
    Tile { digit: 2, name: b"Band scope", page: 0 },
    Tile { digit: 3, name: b"Activity", page: 0 },
    Tile { digit: 4, name: b"RDS survey", page: 25 },
    Tile { digit: 5, name: b"Triangulate", page: 27 },
    Tile { digit: 6, name: b"Close Call", page: 21 },
    Tile { digit: 7, name: b"GPS", page: 17 },
    Tile { digit: 8, name: b"Unattended", page: 38 },
    Tile { digit: 9, name: b"Spectrum", page: SPECTRUM },
    Tile { digit: 0, name: b"More tools", page: MORE },
];

const MORE_ROWS: [(&[u8], u8); 10] = [
    (b"Hit log", 2),
    (b"Yagi bearing", 28),
    (b"DSC watch", 29),
    (b"LoRa watch", 33),
    (b"Geiger", GEIGER),
    (b"Sat passes", SATS),
    (b"APRS radar", RADAR),
    (b"CW reader", CW),
    (b"Morse trainer", TRAIN),
    (b"Lookout tools", 24),
];

pub fn is_page(page: u8) -> bool {
    (LAUNCH..=51).contains(&page)
}

/// Remember the page and the selected row BACK should return to.
pub fn push_up(app: &mut App, page: u8, sel: u16) {
    let n = app.lookout_up_n as usize;
    if n < app.lookout_up.len() {
        app.lookout_up[n] = page;
        app.lookout_up_sel[n] = sel.min(255) as u8;
        app.lookout_up_n += 1;
    }
}

/// The page and row BACK returns to, if a parent was remembered.
pub fn pop_up(app: &mut App) -> Option<(u8, u16)> {
    if app.lookout_up_n == 0 {
        return None;
    }
    app.lookout_up_n -= 1;
    let i = app.lookout_up_n as usize;
    Some((app.lookout_up[i], app.lookout_up_sel[i] as u16))
}

/// BACK to the remembered list row, or to `fallback` on its first row.
pub fn return_up(app: &mut App, s: &mut SigScan, fallback: u8) {
    if let Some((page, sel)) = pop_up(app) {
        s.page = page;
        s.sel = sel;
    } else {
        s.page = fallback;
        s.sel = 0;
    }
}

/// DOWN moves down the list and UP moves up. `wrap` matches the launcher.
pub(crate) fn step_list(sel: u16, n: u16, down: bool, wrap: bool) -> u16 {
    if n == 0 {
        return 0;
    }
    let sel = sel.min(n - 1);
    if down {
        if sel + 1 < n {
            sel + 1
        } else if wrap {
            0
        } else {
            sel
        }
    } else if sel > 0 {
        sel - 1
    } else if wrap {
        n - 1
    } else {
        0
    }
}

/// First row to draw so `sel` stays on a page of `vis` rows.
pub(crate) fn window_start(sel: u16, n: u16, vis: u16) -> u16 {
    if vis == 0 || n <= vis {
        return 0;
    }
    let sel = sel.min(n - 1);
    sel.saturating_sub(vis - 1).min(n - vis)
}

/// Selected list rows use the same inverted bar as Ferrite menus.
pub(crate) fn pick_colors(on: bool) -> (u16, u16) {
    if on {
        (BLUE_FG, BLUE)
    } else {
        (TEXT, BG)
    }
}

/// The More tools list, opened from the Tools menu. BACK returns to that menu.
pub fn open_more_tools(app: &mut App) -> Screen {
    app.lookout_from = 2;
    app.lookout_menu_sub = false;
    app.lookout_up_n = 0;
    let mut s = blank(MORE);
    s.sel = 0;
    Screen::ScanSig(s)
}

/// Open the launcher. `from` is 0 for home and 1 for the activity scan.
pub fn open_launcher(app: &mut App, from: u8) -> Screen {
    app.lookout_from = from;
    app.lookout_menu_sub = false;
    app.lookout_up_n = 0;
    if app.safe_boot {
        return sigint::open_page(app, 16);
    }
    // Opening the launcher does not retune and does not clear the session skip list.
    let mut s = blank(LAUNCH);
    s.since = app.now;
    s.profile = app.sigint.profile;
    Screen::ScanSig(s)
}

fn blank(page: u8) -> SigScan {
    SigScan {
        at: 0,
        page,
        sel: 0,
        hold: 0,
        since: 0,
        paused: false,
        rssi: -127,
        dtmf: [0; 8],
        dtmf_n: 0,
        profile: 0,
        since_prio: 0,
        prio: false,
        close_look: false,
        seg: 0,
        floor: ferrite_core::sigint::FLOOR_START,
        floor_seen: false,
        jump_back: 0,
        jump_mode: 0,
        hang_at: 0,
    }
}

fn go(app: &mut App, page: u8) -> SigScan {
    if page == 0 {
        app.lookout_last = 3;
    } else {
        app.lookout_last = page;
    }
    app.lookout_entry = page;
    // open_page starts a fresh scanner and drops the hold. A tool opened from the launcher
    // must keep the frequency the slot had before Lookout moved the receiver.
    let hold = app.sigint_hold;
    let tuned = app.sigint_tuned;
    let opened = match sigint::open_page(app, page) {
        Screen::ScanSig(s) => s,
        _ => blank(page),
    };
    if app.sigint_hold.is_none() {
        app.sigint_hold = hold;
    }
    app.sigint_tuned = tuned;
    opened
}

fn open_tile(app: &mut App, digit: u8) -> SigScan {
    app.lookout_up_n = 0;
    if digit == 2 {
        app.lookout_last = 2;
        app.lookout_entry = 2;
        app.open(Dest::BandScope);
        return match app.screen {
            Screen::ScanSig(s) => s,
            _ => blank(LAUNCH),
        };
    }
    let page = TILES.iter().find(|t| t.digit == digit).map(|t| t.page).unwrap_or(LAUNCH);
    let launch_sel = TILES.iter().position(|t| t.digit == digit).map(|i| i as u16 + 1).unwrap_or(0);
    if page == MORE {
        push_up(app, LAUNCH, launch_sel);
        let mut s = blank(MORE);
        s.sel = 0;
        return s;
    }
    if page == SPECTRUM {
        #[cfg(feature = "bench")]
        {
            app.show_toast(b"Spectrum", b"TX image only", false);
            return blank(LAUNCH);
        }
        #[cfg(not(feature = "bench"))]
        {
            push_up(app, LAUNCH, launch_sel);
            app.lookout_last = SPECTRUM;
            app.lookout_entry = SPECTRUM;
            let s = blank(SPECTRUM);
            app.v8.centre = app.slot(app.active).freq();
            app.v8.bin = 0;
            app.v8.swept = false;
            app.v8.live = [-127; BINS];
            app.v8.peak = [-127; BINS];
            app.v8.mark = (BINS / 2) as u8;
            app.sigint_tuned = false;
            return s;
        }
    }
    push_up(app, LAUNCH, launch_sel);
    go(app, page)
}

/// 1-9 are the first nine More tools rows; 0 is the tenth.
fn more_sel(d: u8) -> Option<u16> {
    match d {
        1..=9 => Some((d - 1) as u16),
        0 => Some(9),
        _ => None,
    }
}

fn open_more(app: &mut App, sel: u16) -> SigScan {
    let page = MORE_ROWS[sel as usize % MORE_ROWS.len()].1;
    if matches!(page, GEIGER | SATS | RADAR | CW | TRAIN) {
        #[cfg(feature = "bench")]
        {
            app.show_toast(b"Lookout", b"TX image only", false);
            return blank(MORE);
        }
        #[cfg(not(feature = "bench"))]
        {
            push_up(app, MORE, sel);
            app.lookout_last = page;
            app.lookout_entry = page;
            let s = blank(page);
            if page == GEIGER {
                app.v8.geiger_lo = -110;
                app.v8.geiger_hi = -60;
                app.sigint_hold = Some((app.active, app.slot(app.active).freq(), app.slot(app.active).cfg().mode));
            }
            if page == TRAIN {
                ask_train(app);
            }
            return s;
        }
    }
    push_up(app, MORE, sel);
    go(app, page)
}

fn leave_tool(app: &mut App, s: &mut SigScan) {
    sigint::leave(app);
    // BACK goes up one level: the list that opened this tool, on the row that opened it.
    return_up(app, s, LAUNCH);
}

pub fn key(mut s: SigScan, app: &mut App, key: Key, store: &impl ChannelStore) -> SigScan {
    match s.page {
        LAUNCH => match key {
            Key::Exit => {
                if app.lookout_from == 1 {
                    s.page = 0;
                    s.sel = 0;
                    return s;
                }
                sigint::leave(app);
                app.back();
                return match app.screen {
                    Screen::ScanSig(s) => s,
                    _ => s,
                };
            }
            Key::Menu if s.sel == 0 => return open_last(app),
            Key::Menu => {
                let digit = TILES.get(s.sel as usize - 1).map(|t| t.digit).unwrap_or(1);
                return open_tile(app, digit);
            }
            Key::Down => s.sel = step_list(s.sel, 11, true, true),
            Key::Up => s.sel = step_list(s.sel, 11, false, true),
            Key::Digit(d) => return open_tile(app, d),
            _ => {}
        },
        MORE => match key {
            Key::Exit => {
                if app.lookout_up_n > 0 {
                    return_up(app, &mut s, LAUNCH);
                } else if app.lookout_from == 2 {
                    // Opened from the Tools menu: BACK returns there, not to the launcher.
                    app.back();
                    return s;
                } else {
                    s.page = LAUNCH;
                    s.sel = 0;
                }
            }
            Key::Down => s.sel = step_list(s.sel, MORE_ROWS.len() as u16, true, false),
            Key::Up => s.sel = step_list(s.sel, MORE_ROWS.len() as u16, false, false),
            Key::Menu => return open_more(app, s.sel),
            Key::Digit(d) => {
                if let Some(sel) = more_sel(d) {
                    return open_more(app, sel);
                }
            }
            _ => {}
        },
        SPECTRUM => {
            #[cfg(not(feature = "bench"))]
            spectrum_key(app, &mut s, key);
            #[cfg(feature = "bench")]
            if key == Key::Exit {
                leave_tool(app, &mut s);
            }
        }
        GEIGER => {
            #[cfg(not(feature = "bench"))]
            geiger_key(app, &mut s, key);
            #[cfg(feature = "bench")]
            if key == Key::Exit {
                leave_tool(app, &mut s);
            }
        }
        SATS => {
            #[cfg(not(feature = "bench"))]
            sat_key(app, &mut s, key);
            #[cfg(feature = "bench")]
            if key == Key::Exit {
                leave_tool(app, &mut s);
            }
        }
        RADAR => match key {
            Key::Exit => leave_tool(app, &mut s),
            Key::Down => {
                let n = store.data().stations();
                if n > 0 {
                    s.sel = step_list(s.sel, n, true, false);
                }
            }
            Key::Up => {
                let n = store.data().stations();
                if n > 0 {
                    s.sel = step_list(s.sel, n, false, false);
                }
            }
            _ => {}
        },
        CW if key == Key::Exit => leave_tool(app, &mut s),
        TRAIN => {
            #[cfg(not(feature = "bench"))]
            train_key(app, &mut s, key);
            #[cfg(feature = "bench")]
            if key == Key::Exit {
                leave_tool(app, &mut s);
            }
        }
        _ => {}
    }
    s
}

fn open_last(app: &mut App) -> SigScan {
    match app.lookout_last {
        0 | 6 => open_tile(app, 1),
        2 => open_tile(app, 2),
        3 => open_tile(app, 3),
        SPECTRUM => open_tile(app, 9),
        p if p >= GEIGER => {
            app.lookout_entry = p;
            let s = blank(p);
            #[cfg(not(feature = "bench"))]
            if p == TRAIN {
                ask_train(app);
            }
            s
        }
        p => go(app, p),
    }
}

#[cfg(not(feature = "bench"))]
fn spectrum_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit if s.sel == 1 => {
            s.sel = 0;
        }
        Key::Exit => leave_tool(app, s),
        Key::Left if s.sel == 1 => app.v8.focus = app.v8.focus.checked_sub(1).unwrap_or(3),
        Key::Right if s.sel == 1 => app.v8.focus = (app.v8.focus + 1) % 4,
        Key::Left => app.v8.mark = app.v8.mark.saturating_sub(1),
        Key::Right => app.v8.mark = (app.v8.mark + 1).min(BINS as u8 - 1),
        Key::Up if s.sel == 0 => s.sel = 1,
        Key::Down if s.sel == 0 => s.sel = 1,
        Key::Up | Key::Down if s.sel == 1 => spectrum_adjust(app, key == Key::Up),
        Key::Digit(1) => app.v8.peak_on = !app.v8.peak_on,
        Key::Digit(3) => {
            let n = lookout8::STEPS.len() as u8;
            app.v8.step = (app.v8.step + 1) % n;
            app.v8.live = [-127; BINS];
            app.v8.peak = [-127; BINS];
            app.v8.swept = false;
            app.v8.bin = 0;
        }
        Key::Digit(5) => app.v8.wf_on = !app.v8.wf_on,
        Key::Menu => {
            let freq = marker_freq(app);
            let slot = app.active;
            // Keep the marker. leave() would put the slot back where the sweep found it.
            app.sigint_hold = None;
            app.sigint_tuned = false;
            app.set_vfo(slot, freq);
            app.out.push(RadioCmd::SlotParam {
                slot,
                param: ferrite_core::msg::Param::Mode,
                value: if ferrite_core::bandplan::am(freq) { 2 } else { 0 },
            });
            app.go_home();
        }
        _ => {}
    }
}

#[cfg(not(feature = "bench"))]
/// Band, step, threshold and squelch. Span is step times the bin count, so it follows the step.
/// HF and 6 m stay out: those bands move the relay.
fn spectrum_adjust(app: &mut App, up: bool) {
    match app.v8.focus % 4 {
        0 => {
            let bands = &crate::slot::BANDS[2..];
            let cur = bands.iter().position(|b| app.v8.centre >= b.lo && app.v8.centre < b.hi).unwrap_or(1);
            let next = if up { (cur + 1) % bands.len() } else { cur.checked_sub(1).unwrap_or(bands.len() - 1) };
            app.v8.centre = bands[next].start;
            app.v8.live = [-127; BINS];
            app.v8.peak = [-127; BINS];
            app.v8.bin = 0;
            app.v8.swept = false;
            app.sigint_tuned = false;
        }
        1 => {
            let n = lookout8::STEPS.len() as u8;
            app.v8.step = if up { (app.v8.step + 1) % n } else { app.v8.step.checked_sub(1).unwrap_or(n - 1) };
            app.v8.live = [-127; BINS];
            app.v8.peak = [-127; BINS];
            app.v8.bin = 0;
            app.v8.swept = false;
        }
        2 => {
            let s = app.prefs.squelch;
            app.prefs.squelch = if up { (s + 1).min(20) } else { s.saturating_sub(1).max(6) };
        }
        _ => app.step_squelch(if up { 1 } else { -1 }),
    }
}

#[cfg(not(feature = "bench"))]
fn marker_freq(app: &App) -> Freq10 {
    let step = app.v8.step_hz10();
    let half = (BINS as u32 / 2) * step;
    let start = app.v8.centre.saturating_sub(half);
    start + app.v8.mark as u32 * step
}

#[cfg(not(feature = "bench"))]
fn geiger_key(app: &mut App, s: &mut SigScan, key: Key) {
    let slot = app.active;
    let f = app.slot(slot).freq();
    match key {
        Key::Exit => leave_tool(app, s),
        Key::Menu => {
            app.v8.geiger_lo = s.rssi;
            if app.v8.geiger_hi <= app.v8.geiger_lo {
                app.v8.geiger_hi = app.v8.geiger_lo + 20;
            }
        }
        Key::Left => {
            app.set_vfo(slot, f.saturating_sub(1_250));
        }
        Key::Right => {
            app.set_vfo(slot, f.saturating_add(1_250));
        }
        Key::Digit(1) => s.paused = !s.paused,
        Key::Digit(2) => app.set_vfo(slot, ferrite_core::freq::mhz(146) + 56_500),
        Key::Digit(3) => app.set_vfo(slot, ferrite_core::freq::mhz(146) + 52_000),
        Key::Digit(4) => app.set_vfo(slot, ferrite_core::freq::mhz(446)),
        Key::Digit(5) => app.set_vfo(slot, ferrite_core::freq::mhz(223) + 50_000),
        Key::Digit(6) => app.set_vfo(slot, ferrite_core::freq::mhz(52) + 52_500),
        _ => {}
    }
}

#[cfg(not(feature = "bench"))]
fn sat_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit => leave_tool(app, s),
        Key::Down => {
            let n = app.sat_data().passes().min(8) as u16;
            if n > 0 {
                s.sel = step_list(s.sel, n, true, false);
            }
        }
        Key::Up => {
            let n = app.sat_data().passes().min(8) as u16;
            if n > 0 {
                s.sel = step_list(s.sel, n, false, false);
            }
        }
        Key::Menu => {
            // Receive only: tune the downlink. The uplink is never keyed from this page.
            let d = app.sat_data();
            if let Some(p) = d.pass(s.sel.min(d.passes().saturating_sub(1) as u16) as u8) {
                if let Some(sat) = d.sat(p.sat) {
                    if let Some(tp) = sat.tp(0) {
                        if tp.down != 0 {
                            let slot = app.active;
                            app.sigint_hold = Some((slot, app.slot(slot).freq(), app.slot(slot).cfg().mode));
                            app.out.push(RadioCmd::TuneSlot { slot, freq: tp.down });
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

#[cfg(not(feature = "bench"))]
fn train_key(app: &mut App, s: &mut SigScan, key: Key) {
    match key {
        Key::Exit => leave_tool(app, s),
        Key::Menu => play_train(app),
        Key::Digit(n) if (1..=4).contains(&n) => {
            let pick = app.v8.train_choice[(n - 1) as usize];
            if pick == app.v8.train_asked {
                app.v8.train_score = app.v8.train_score.saturating_add(1);
            }
            if app.v8.train_score >= 8 && (app.v8.train_lesson as usize) + 2 < KOCH.len() {
                app.v8.train_lesson += 1;
                app.v8.train_score = 0;
            }
            ask_train(app);
            play_train(app);
        }
        _ => {}
    }
    let _ = s;
}

#[cfg(not(feature = "bench"))]
fn ask_train(app: &mut App) {
    let n = (app.v8.train_lesson as usize + 2).min(KOCH.len());
    let asked = KOCH[app.now as usize % n];
    app.v8.train_asked = asked;
    // Four distinct letters. The first lesson has only two Koch letters, so the
    // other choices come from the next letters in the same alphabet.
    let pool = n.max(4).min(KOCH.len());
    let mut choice = [0u8; 4];
    choice[0] = asked;
    let mut filled = 1usize;
    let mut k = 1usize;
    while filled < 4 && k < 64 {
        let ch = KOCH[(app.now as usize + k * 5) % pool];
        if !choice[..filled].contains(&ch) {
            choice[filled] = ch;
            filled += 1;
        }
        k += 1;
    }
    let rot = app.now as usize % 4;
    for i in 0..4 {
        app.v8.train_choice[i] = choice[(i + rot) % 4];
    }
}

#[cfg(not(feature = "bench"))]
fn play_train(app: &mut App) {
    // Local beep only. This path never keys the transmitter.
    app.out.push(RadioCmd::Beep { hz: 700, ms: 80 });
}

pub fn tick(s: SigScan, app: &mut App, live: &LiveAll) {
    super::sigint::hold_sweep(app, live);
    #[cfg(not(feature = "bench"))]
    let mut s = s;
    match s.page {
        #[cfg(not(feature = "bench"))]
        SPECTRUM => spectrum_tick(app, live),
        #[cfg(not(feature = "bench"))]
        GEIGER => geiger_tick(app, live, &mut s),
        #[cfg(not(feature = "bench"))]
        SATS => sat_tick(app, live),
        _ => {}
    }
    app.screen = Screen::ScanSig(s);
}

#[cfg(not(feature = "bench"))]
fn spectrum_tick(app: &mut App, live: &LiveAll) {
    let slot = app.active;
    if app.v8.centre == 0 {
        app.v8.centre = app.slot(slot).freq();
    }
    let step = app.v8.step_hz10();
    let half = (BINS as u32 / 2) * step;
    let start = app.v8.centre.saturating_sub(half);
    let bin = app.v8.bin as usize % BINS;
    let freq = start + bin as u32 * step;
    let lv = live.slots[slot as usize];
    if !app.sigint_tuned || lv.freq != freq {
        if app.sigint_hold.is_none() {
            app.sigint_hold = Some((slot, app.slot(slot).freq(), app.slot(slot).cfg().mode));
        }
        app.out.push(RadioCmd::Scan { slot, on: false });
        app.out.push(RadioCmd::TuneSlot { slot, freq });
        app.sigint_tuned = true;
        app.v8.geiger_at = app.now;
        return;
    }
    if app.now.wrapping_sub(app.v8.geiger_at) < 15 {
        return;
    }
    app.v8.live[bin] = lv.rssi_raw;
    if app.v8.peak_on && lv.rssi_raw > app.v8.peak[bin] {
        app.v8.peak[bin] = lv.rssi_raw;
    }
    app.v8.bin = ((bin + 1) % BINS) as u8;
    if app.v8.bin == 0 {
        app.v8.swept = true;
    }
    if app.v8.bin == 0 && app.v8.wf_on {
        let row = app.v8.wf_at as usize % lookout8::WF_ROWS;
        for i in 0..BINS {
            let v = app.v8.live[i].clamp(-120, -40);
            app.v8.wf[row][i] = ((v + 120) * 255 / 80) as u8;
        }
        app.v8.wf_at = app.v8.wf_at.wrapping_add(1);
    }
    app.sigint_tuned = false;
}

#[cfg(not(feature = "bench"))]
fn geiger_tick(app: &mut App, live: &LiveAll, s: &mut SigScan) {
    let rssi = live.slots[app.active as usize].rssi_raw;
    s.rssi = rssi;
    if rssi > app.v8.geiger_hi {
        app.v8.geiger_hi = rssi;
    }
    if s.paused {
        return;
    }
    let rate = lookout8::State::geiger_rate(rssi, app.v8.geiger_lo, app.v8.geiger_hi);
    let gap = 1000 / rate.max(1) as u32;
    if app.now.wrapping_sub(app.v8.geiger_at) >= gap {
        app.v8.geiger_at = app.now;
        app.out.push(RadioCmd::Beep { hz: 900, ms: 20 });
    }
}

#[cfg(not(feature = "bench"))]
fn sat_tick(app: &mut App, live: &LiveAll) {
    let _ = live;
    // Keep the held downlink. No uplink command is sent from this page.
    let _ = app;
}

pub fn draw(app: &App, lcd: &mut impl Panel, s: SigScan, cx: &Cx<impl ChannelStore>) {
    #[cfg(feature = "bench")]
    let _ = cx;
    match s.page {
        LAUNCH => draw_launch(app, lcd, s),
        MORE => draw_more(lcd, s),
        #[cfg(not(feature = "bench"))]
        SPECTRUM => draw_spectrum(app, lcd, s),
        #[cfg(not(feature = "bench"))]
        GEIGER => draw_geiger(app, lcd, s),
        #[cfg(not(feature = "bench"))]
        SATS => draw_sats(app, lcd, s),
        #[cfg(not(feature = "bench"))]
        RADAR => draw_radar(app, lcd, s, cx),
        #[cfg(not(feature = "bench"))]
        CW => draw_cw(app, lcd, cx),
        #[cfg(not(feature = "bench"))]
        TRAIN => draw_train(app, lcd),
        #[cfg(feature = "bench")]
        SPECTRUM | GEIGER | SATS | RADAR | CW | TRAIN => title(lcd, b"Lookout"),
        _ => {}
    }
}

fn title(lcd: &mut impl Panel, text: &[u8]) {
    w::field(lcd, 8, W - 16, 24, 44, 40, text, &w::st(&BODY_B, TEXT, BG, Align::Left));
}

fn line(lcd: &mut impl Panel, y: i32, text: &[u8]) {
    w::field(lcd, 8, W - 16, y, y + 18, y + 14, text, &w::st(&BODY, TEXT, BG, Align::Left));
}

fn draw_launch(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Lookout");
    let last = last_name(app.lookout_last);
    let mut row = Buf::<28>::new();
    let _ = uwrite!(row, "Last: ");
    row.push(last);
    let (fg, bg) = pick_colors(s.sel == 0);
    w::field(lcd, 8, W - 16, 48, 66, 62, row.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
    for (i, t) in TILES.iter().enumerate() {
        let y = 72 + (i as i32 / 2) * 36;
        let x = if i % 2 == 0 { 8 } else { 124 };
        let mut b = Buf::<18>::new();
        let _ = uwrite!(b, "{} ", t.digit);
        b.push(t.name);
        let (fg, bg) = pick_colors(s.sel as usize == i + 1);
        w::field(lcd, x, 108, y, y + 18, y + 14, b.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
    }
    if !cfg!(feature = "bench") {
        line(lcd, 262, b"Receive only");
    }
}

fn last_name(page: u8) -> &'static [u8] {
    match page {
        0 | 6 => b"Busy bands",
        2 => b"Band scope",
        3 => b"Activity scan",
        25 => b"RDS survey",
        27 => b"Triangulate",
        21 => b"Close Call",
        17 => b"GPS",
        38 => b"Unattended",
        SPECTRUM => b"Spectrum",
        GEIGER => b"Geiger",
        SATS => b"Sat passes",
        RADAR => b"APRS radar",
        CW => b"CW reader",
        TRAIN => b"Trainer",
        _ => b"Busy bands",
    }
}

fn draw_more(lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"More tools");
    for (i, (name, _)) in MORE_ROWS.iter().enumerate() {
        let y = 48 + i as i32 * 23;
        let (fg, bg) = pick_colors(s.sel as usize == i);
        let mut row = Buf::<20>::new();
        let digit = if i < 9 { i as u8 + 1 } else { 0 };
        let _ = uwrite!(row, "{} ", digit);
        row.push(name);
        w::field(lcd, 8, W - 16, y, y + 20, y + 15, row.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
    }
}

#[cfg(not(feature = "bench"))]
fn draw_spectrum(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Spectrum");
    let step = app.v8.step_hz10();
    let span = step * BINS as u32;
    let mut strip = Buf::<40>::new();
    let f = app.v8.centre;
    let band = crate::slot::band_name(f);
    let sql = app.slot(app.active).cfg().squelch;
    let _ = uwrite!(strip, "{} {}k {}k T{} S{}", band, span / 100, step / 100, app.prefs.squelch, sql);
    if app.v8.peak_on {
        strip.push(b" Pk");
    }
    if app.v8.wf_on {
        strip.push(b" WF");
    }
    if s.sel == 1 {
        strip.push(match app.v8.focus % 4 {
            0 => b" band".as_slice(),
            1 => b" step".as_slice(),
            2 => b" thr".as_slice(),
            _ => b" sql".as_slice(),
        });
    }
    line(lcd, 46, strip.as_bytes());
    let freq = marker_freq(app);
    let mut rd = Buf::<28>::new();
    let mhz = freq / 100_000;
    let khz = (freq / 100) % 1000;
    let _ = uwrite!(rd, "M {}.{}", mhz, khz);
    line(lcd, 64, rd.as_bytes());
    let top = 86;
    let base = 200;
    if !app.v8.swept {
        lcd.fill(0, top, W, base - top + 1, BG);
        line(lcd, 130, b"Sweeping...");
    } else {
        // The placeholder sits across the plot. Clear that band, then repaint each column.
        lcd.fill(0, 124, W, 18, BG);
        for i in 0..BINS {
            let x = (i * 4) as i32;
            lcd.fill(x, top, 3, base - top, BG);
            let v = app.v8.live[i].clamp(-120, -40);
            let h = ((v + 120) * 110 / 80) as i32;
            lcd.fill(x, base - h, 3, h.max(1), if i == app.v8.mark as usize { AMBER } else { GREEN });
            if app.v8.peak_on {
                let p = app.v8.peak[i].clamp(-120, -40);
                let ph = ((p + 120) * 110 / 80) as i32;
                lcd.fill(x, base - ph, 3, 1, TEXT);
            }
        }
    }
    if app.v8.wf_on {
        for r in 0..lookout8::WF_ROWS {
            let src = (app.v8.wf_at as usize + r) % lookout8::WF_ROWS;
            for (i, c) in app.v8.wf[src].iter().enumerate() {
                let color = if *c > 160 { AMBER } else if *c > 20 { GREEN } else { BG };
                lcd.fill((i * 4) as i32, 206 + r as i32 * 4, 3, 3, color);
            }
        }
    }
}

#[cfg(not(feature = "bench"))]
fn draw_geiger(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Geiger");
    let f = app.slot(app.active).freq();
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "{}.{}  RX only", f / 100_000, (f / 100) % 1000);
    line(lcd, 52, b.as_bytes());
    let mut r = Buf::<28>::new();
    let rate = lookout8::State::geiger_rate(s.rssi, app.v8.geiger_lo, app.v8.geiger_hi);
    let _ = uwrite!(r, "RSSI {}  {} /s", s.rssi, rate);
    line(lcd, 80, r.as_bytes());
    line(lcd, 110, if s.paused { b"Held" } else { b"Clicks on" });
    line(lcd, 140, b"2-6 fox hunt");
}

#[cfg(not(feature = "bench"))]
fn draw_sats(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Sat passes");
    let d = app.sat_data();
    if d.passes() == 0 {
        line(lcd, 60, b"No passes stored");
        line(lcd, 84, b"Load satellites");
        line(lcd, 108, b"Receive only");
        return;
    }
    let n = d.passes().min(8);
    // Each row owns a full body line, so a pass name cannot leave ink under the next row.
    lcd.fill(0, 48, W, 8 * 20, BG);
    for i in 0..n {
        let Some(p) = d.pass(i) else { continue };
        let mut name = [b'?'; 12];
        let mut show = 1usize;
        if let Some(sat) = d.sat(p.sat) {
            let n = sat.name();
            show = n.len().min(12);
            name[..show].copy_from_slice(&n[..show]);
        }
        let mut b = Buf::<28>::new();
        b.push(&name[..show]);
        let _ = uwrite!(b, "  el {}", p.max_el);
        let y = 52 + i as i32 * 20;
        let (fg, bg) = pick_colors(s.sel == i as u16);
        w::field(lcd, 8, W - 16, y, y + 17, y + 13, b.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
    }
}

#[cfg(not(feature = "bench"))]
fn draw_radar(app: &App, lcd: &mut impl Panel, s: SigScan, cx: &Cx<impl ChannelStore>) {
    title(lcd, b"APRS radar");
    let n = cx.store.data().stations();
    let mut h = Buf::<28>::new();
    let _ = uwrite!(h, "{} heard  RX only", n);
    line(lcd, 46, h.as_bytes());
    // North-up plot. Positions are degrees x 1e7; the range math wants millionths.
    let cx0 = 120;
    let cy0 = 156;
    let radius = 56;
    // Rings, crosshair, and blips share the plot on purpose.
    let _plot = w::overlap_ok();
    ring(lcd, cx0, cy0, radius / 2, SUB);
    ring(lcd, cx0, cy0, radius, SUB);
    lcd.fill(cx0 - radius, cy0, radius * 2, 1, SUB);
    lcd.fill(cx0, cy0 - radius, 1, radius * 2, SUB);
    lcd.fill(cx0 - 1, cy0 - radius - 8, 2, 6, TEXT);
    w::field(lcd, cx0 - 8, 16, cy0 - radius - 24, cy0 - radius - 8, cy0 - radius - 11, b"N", &w::st(&BODY_B, TEXT, BG, Align::Center));
    lcd.fill(cx0 - 2, cy0 - 2, 4, 4, GREEN);
    if n == 0 {
        line(lcd, 230, b"No stations heard");
        if !app.gps_ok {
            line(lcd, 250, b"No fix: list only");
        }
        return;
    }
    let sel = s.sel.min(n - 1);
    let here = app.gps_ok.then_some((app.gps_lat / 10, app.gps_lon / 10));
    let mut far = 1u32;
    if let Some(here) = here {
        for i in 0..n.min(24) {
            let Some(st) = cx.store.data().station_ram(i) else { continue };
            let Some(pos) = st.pos else { continue };
            let (dist, _) = uaprs::geo::distance_bearing(here, (pos.lat / 10, pos.lon / 10));
            far = far.max(dist);
        }
    }
    for i in 0..n.min(24) {
        let Some(st) = cx.store.data().station_ram(i) else { continue };
        let Some(pos) = st.pos else { continue };
        let Some(here) = here else { continue };
        let (dist, brg) = uaprs::geo::distance_bearing(here, (pos.lat / 10, pos.lon / 10));
        let reach = (dist as i32 * radius / far as i32).min(radius);
        // 16-bit sine table is not on this path. Place the blip from the bearing in 8 steps.
        let (dx, dy) = match brg / 45 {
            0 => (0, -reach),
            1 => (reach * 7 / 10, -reach * 7 / 10),
            2 => (reach, 0),
            3 => (reach * 7 / 10, reach * 7 / 10),
            4 => (0, reach),
            5 => (-reach * 7 / 10, reach * 7 / 10),
            6 => (-reach, 0),
            _ => (-reach * 7 / 10, -reach * 7 / 10),
        };
        lcd.fill(cx0 + dx - 2, cy0 + dy - 2, 4, 4, if sel == i { AMBER } else { GREEN });
    }
    let Some(st) = cx.store.data().station_ram(sel) else { return };
    let mut b = Buf::<32>::new();
    b.push(st.call.as_bytes());
    if let (Some(here), Some(pos)) = (here, st.pos) {
        let (dist, brg) = uaprs::geo::distance_bearing(here, (pos.lat / 10, pos.lon / 10));
        let mut far = Buf::<16>::new();
        crate::screens::gps::dist_u(dist, app.set.units, &mut far);
        b.push(b" ");
        b.push(far.as_bytes());
        let _ = uwrite!(b, " {}", brg);
    } else {
        let _ = uwrite!(b, " {}s", st.ago_s);
    }
    line(lcd, 230, b.as_bytes());
    if !app.gps_ok {
        line(lcd, 250, b"No fix: list only");
    }
}

#[cfg(not(feature = "bench"))]
fn ring(lcd: &mut impl Panel, cx: i32, cy: i32, r: i32, color: u16) {
    for deg in (0..360).step_by(10) {
        let x = cx + crate::screens::lists::sin10(deg * 10) * r / 4096;
        let y = cy - crate::screens::lists::cos10(deg * 10) * r / 4096;
        lcd.fill(x, y, 2, 2, color);
    }
}

#[cfg(not(feature = "bench"))]
fn draw_cw(app: &App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
    title(lcd, b"CW reader");
    let heard = cx.live.slots[app.active as usize].cw;
    let text = heard.text();
    if text.as_bytes().is_empty() {
        line(lcd, 60, b"No Morse yet");
    } else {
        line(lcd, 60, text.as_bytes());
    }
    line(lcd, 100, b"Tone Morse on this slot");
    line(lcd, 124, b"Receive only");
}

#[cfg(not(feature = "bench"))]
fn draw_train(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"Trainer");
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "Lesson {}  {}/8", app.v8.train_lesson + 1, app.v8.train_score);
    line(lcd, 52, b.as_bytes());
    line(lcd, 80, b"Which letter?");
    for (i, ch) in app.v8.train_choice.iter().enumerate() {
        let mut c = Buf::<8>::new();
        let _ = uwrite!(c, "{} {}", i + 1, *ch as char);
        line(lcd, 110 + i as i32 * 22, c.as_bytes());
    }
}

pub fn hints(s: SigScan) -> super::Hints {
    use crate::hints;
    match s.page {
        LAUNCH => hints!("OK" "Open", "BACK" "Home"),
        MORE => hints!("OK" "Open", "BACK" "Back"),
        SPECTRUM if s.sel == 1 => hints!("OK" "Tune", "UP" "Step", "BACK" "Plot"),
        SPECTRUM => hints!("OK" "Tune", "UP" "Step", "BACK" "Back"),
        GEIGER => hints!("OK" "Zero", "UP" "Hold", "BACK" "Back"),
        SATS => hints!("OK" "Tune", "BACK" "Back"),
        TRAIN => hints!("OK" "Play", "BACK" "Back"),
        RADAR => hints!("BACK" "Back"),
        CW => hints!("BACK" "Back"),
        _ => hints!("BACK" "Back"),
    }
}
