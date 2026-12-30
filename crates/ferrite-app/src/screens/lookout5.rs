//! Lookout v5 pages on the activity-scan screen. Receive only.

use super::sigint::SigScan;
use crate::chan::{Channel, ChannelStore, FLAG_RX_ONLY, NO_ZONE};
use crate::slot::DEFAULT_CFG;
use crate::{App, Screen};
use ferrite_core::freq::Freq10;
use ferrite_core::keys::Key;
use ferrite_core::lookout5::{self, Bearing, Reading, Station};
use ferrite_core::msg::{BroadcastCmd, LiveAll, ModeLive, RadioCmd};
use ferrite_core::sigint;
use ferrite_ui::fonts::{BODY, BODY_B};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

const TOOLS: [&[u8]; 10] = [
    b"RDS survey",
    b"Triangulate",
    b"Yagi bearing",
    b"DSC watch",
    b"Repeater save",
    b"Overnight",
    b"Morning summary",
    b"LoRa watch",
    b"Close Call",
    b"Unattended",
];

/// Page each tools row opens. The rows and the page numbers are not the same sequence.
/// Unattended opens its settings. The rotation itself is started from that page.
const TOOL_PAGE: [u8; 10] = [25, 26, 27, 29, 30, 31, 32, 33, 21, 38];

/// Handle a key on a v5 page. Returns the updated scan state.
pub fn key(mut s: SigScan, app: &mut App, key: Key, store: &impl ChannelStore) -> SigScan {
    match key {
        Key::Exit if app.v5.dark => {
            app.v5.dark = false;
            s.page = 32;
        }
        Key::Exit if s.page == 24 => {
            s.page = if matches!(app.lookout_from, 0 | 1) { 44 } else { 0 };
        }
        Key::Exit if s.page == 38 => {
            s.seg = 0;
            s.at = 0;
            s.page = if matches!(app.lookout_from, 0 | 1) { 44 } else { 24 };
        }
        Key::Exit if s.page == 26 => {
            s.page = 25;
        }
        Key::Exit => {
            stop_tools(app);
            s.page = if matches!(app.lookout_from, 0 | 1) { 44 } else { 24 };
        }
        Key::Up if s.page == 24 => s.sel = (s.sel + 1).min(TOOLS.len() as u16 - 1),
        Key::Down if s.page == 24 => s.sel = s.sel.saturating_sub(1),
        Key::Up if s.page == 38 => s.sel = (s.sel + 1).min(8),
        Key::Down if s.page == 38 => s.sel = s.sel.saturating_sub(1),
        Key::Menu if s.page == 38 && s.sel == 0 => {
            super::unattended::start(app);
            return match app.screen {
                Screen::ScanSig(s) => s,
                _ => s,
            };
        }
        Key::Menu | Key::Left | Key::Right if s.page == 38 => {
            unattended_change(app, s.sel, key != Key::Left);
        }
        Key::Left if s.page == 33 => {
            app.v5.lora_sel = app.v5.lora_sel.checked_sub(1).unwrap_or(lookout5::LORA_PRESETS.len() as u8 - 1);
            app.v5.lora_heard = false;
            app.sigint_tuned = false;
        }
        Key::Right if s.page == 33 => {
            app.v5.lora_sel = (app.v5.lora_sel + 1) % lookout5::LORA_PRESETS.len() as u8;
            app.v5.lora_heard = false;
            app.sigint_tuned = false;
        }
        Key::Up if s.page == 25 => {
            if app.v5.station_n == 0 {
                app.v5.survey_pick = false;
            } else if !app.v5.survey_pick {
                app.v5.survey_pick = true;
                s.sel = 0;
            } else {
                s.sel = (s.sel + 1).min(app.v5.station_n as u16 - 1);
            }
        }
        Key::Down if s.page == 25 => {
            if app.v5.survey_pick && s.sel == 0 {
                app.v5.survey_pick = false;
            } else if app.v5.survey_pick {
                s.sel = s.sel.saturating_sub(1);
            }
        }
        Key::Up | Key::Menu if s.page == 33 => {
            app.v5.lora_sel = (app.v5.lora_sel + 1) % lookout5::LORA_PRESETS.len() as u8;
            app.v5.lora_heard = false;
            app.sigint_tuned = false;
        }
        Key::Menu if s.page == 29 => {
            app.v5.dsc_heard = false;
            app.sigint_tuned = false;
        }
        Key::Up | Key::Menu if matches!(s.page, 26 | 32) => {
            stop_tools(app);
            s.page = 24;
        }
        Key::Up if matches!(s.page, 27..=31) => {
            stop_tools(app);
            s.page = 24;
        }
        Key::Menu if s.page == 24 => {
            let page = TOOL_PAGE[s.sel.min(9) as usize];
            if page == 21 {
                app.v5.close_from = 24;
                s.hold = 0;
                s.close_look = false;
                s.seg = 0;
                app.sigint_tuned = false;
            }
            s.page = page;
            if page == 38 {
                s.sel = 0;
            }
            if page == 25 {
                app.v5.survey_pick = false;
                s.sel = 0;
            }
        }
        Key::Menu if s.page == 25 => {
            if app.v5.survey_on {
                app.v5.survey_on = false;
                app.out.push(RadioCmd::Broadcast(BroadcastCmd::Off));
            } else if app.v5.survey_pick && s.sel < app.v5.station_n as u16 {
                s.page = 26;
            } else {
                start_survey(app);
            }
        }
        Key::Digit(1) if s.page == 25 => start_survey(app),
        Key::Left if s.page == 27 => app.v5.tri_freq = app.v5.tri_freq.saturating_sub(1_250),
        Key::Right if s.page == 27 => app.v5.tri_freq = app.v5.tri_freq.saturating_add(1_250),
        Key::Menu if s.page == 27 => {
            s.paused = !s.paused;
            s.since = app.now;
        }
        Key::Left if s.page == 28 => app.v5.heading = (app.v5.heading + 350) % 360,
        Key::Right if s.page == 28 => app.v5.heading = (app.v5.heading + 10) % 360,
        Key::Menu if s.page == 28 => {
            app.v5.peak = -127;
            app.v5.sweep_at = app.now;
            s.since = app.now;
        }
        Key::Menu if s.page == 30 => save_repeater(app, store),
        Key::Menu if s.page == 31 => {
            app.v5.night_on = true;
            app.v5.dark = true;
            app.v5.night_hits = 0;
            app.v5.night_dsc = 0;
            app.v5.night_lora = 0;
            s.paused = false;
        }
        _ => {}
    }
    s
}

fn start_survey(app: &mut App) {
    app.v5.survey_pick = false;
    app.v5.survey_on = true;
    app.v5.survey_khz = 8810;
    app.v5.survey_phase = 0;
    app.v5.station_n = 0;
    // u32::MAX means the survey clock has not started. Zero is a real millisecond.
    app.v5.sweep_at = u32::MAX;
    app.sigint_tuned = false;
}

fn stop_tools(app: &mut App) {
    if app.v5.survey_on {
        app.v5.survey_on = false;
        app.out.push(RadioCmd::Broadcast(BroadcastCmd::Off));
    }
    app.v5.dark = false;
}

/// Advance the open v5 page.
pub fn tick(mut s: SigScan, app: &mut App, live: &LiveAll) {
    if s.page == 31 && app.v5.night_on && !app.v5.dark {
        // Summary stays up. The watch itself runs on page 31 while dark, or on the scan.
    }
    match s.page {
        25 | 26 => survey_tick(app, live),
        27 => tri_tick(app, live, &s),
        28 => bear_tick(app, live),
        29 => watch_tick(app, live, lookout5::DSC_FREQ, sigint::KIND_DSC),
        31 if app.v5.night_on => night_tick(app, live),
        33 => lora_tick(app, live),
        _ => {}
    }
    if s.page == 31 && app.v5.dark {
        s.rssi = live.slots[app.active as usize].rssi_raw;
    }
    app.screen = Screen::ScanSig(s);
}

fn survey_tick(app: &mut App, live: &LiveAll) {
    if !app.v5.survey_on {
        return;
    }
    let khz = app.v5.survey_khz;
    if khz > 10_790 {
        app.v5.survey_on = false;
        app.out.push(RadioCmd::Broadcast(BroadcastCmd::Off));
        return;
    }
    let want = tune_khz(app);
    let waited = app.now.wrapping_sub(app.v5.sweep_at);
    // A report within 10 kHz counts. The chip can sit one step off, and an exact match then
    // retuned forever. The clock is not restarted on every miss, or a stuck report never times out.
    let matched = matches!(live.mode, ModeLive::Fm { freq, .. } if freq.abs_diff(want) <= 1);
    if !matched {
        if app.v5.sweep_at == u32::MAX {
            app.out.push(RadioCmd::Broadcast(BroadcastCmd::Fm(want)));
            app.sigint_tuned = true;
            app.v5.sweep_at = app.now;
            return;
        }
        if !app.sigint_tuned || waited >= 800 {
            app.out.push(RadioCmd::Broadcast(BroadcastCmd::Fm(want)));
            app.sigint_tuned = true;
        }
        if waited < 5_000 {
            return;
        }
        // The slot can stay on a ham channel while the survey runs. Step on so the walk still
        // reaches the top of the band.
        next_station(app);
        app.v5.sweep_at = app.now;
        return;
    }
    let ModeLive::Fm { ps, rt, rssi, pty, pi, .. } = live.mode else {
        return;
    };
    if !app.sigint_tuned {
        app.sigint_tuned = true;
        app.v5.sweep_at = app.now;
        return;
    }
    let waited = app.now.wrapping_sub(app.v5.sweep_at);
    match app.v5.survey_phase {
        0 => {
            if waited < 350 {
                return;
            }
            app.v5.survey_rssi = rssi;
            if rssi < 18 {
                if rssi < app.v5.floor || app.v5.floor == 8 {
                    app.v5.floor = rssi.max(1);
                }
                next_station(app);
            } else {
                app.v5.survey_phase = 1;
                app.v5.sweep_at = app.now;
            }
        }
        1 => {
            if waited < 1_600 {
                return;
            }
            let mut st = Station::EMPTY;
            st.freq = khz;
            st.ps = ps;
            let n = rt.iter().position(|&b| b == 0).unwrap_or(rt.len()).min(st.rt.len());
            st.rt[..n].copy_from_slice(&rt[..n]);
            st.pi = pi;
            st.pty = pty;
            st.rssi = app.v5.survey_rssi;
            if app.prefs.gps_log && app.gps_ok {
                st.gps = true;
                st.lat = app.gps_lat;
                st.lon = app.gps_lon;
            }
            app.v5.note_station(st);
            app.v5.survey_phase = 2;
            app.sigint_tuned = false;
        }
        2 => {
            // 150 kHz below the carrier.
            if waited < 300 {
                return;
            }
            app.v5.side_lo = rssi;
            app.v5.survey_phase = 3;
            app.sigint_tuned = false;
        }
        _ => {
            if waited < 300 {
                return;
            }
            app.v5.side_hi = rssi;
            let hd = lookout5::hd_likely(app.v5.survey_rssi, app.v5.side_lo, app.v5.side_hi, app.v5.floor);
            let n = app.v5.station_n as usize;
            if let Some(st) = app.v5.stations[..n].iter_mut().find(|s| s.freq == khz) {
                st.hd = hd;
                let st = *st;
                log_station(app, st);
            }
            next_station(app);
        }
    }
}

fn tune_khz(app: &App) -> u16 {
    survey_khz(app)
}

/// FM frequency the survey wants now, in 10 kHz units.
/// Sideband reads stay inside the region's FM band so the last channel can finish.
pub fn survey_khz(app: &App) -> u16 {
    let (lo, hi) = app.fm_range();
    let raw = match app.v5.survey_phase {
        2 => app.v5.survey_khz.saturating_sub(15),
        3 => app.v5.survey_khz.saturating_add(15),
        _ => app.v5.survey_khz,
    };
    raw.clamp(lo, hi)
}

fn next_station(app: &mut App) {
    app.v5.survey_khz = app.v5.survey_khz.saturating_add(20);
    app.v5.survey_phase = 0;
    app.sigint_tuned = false;
}

fn log_station(app: &mut App, st: Station) {
    let freq = st.freq as u32 * 1_000;
    let mut extra = [0u8; 6];
    extra[0] = st.pty;
    extra[1] = st.hd as u8;
    extra[2..6].copy_from_slice(&st.ps[..4]);
    app.sigint.queue_v5(sigint::KIND_RDS, freq, st.rssi as i16, st.pi, app.now / 1000, st.gps, st.lat, st.lon, extra);
    let mut extra2 = [0u8; 6];
    extra2[..4].copy_from_slice(&st.ps[4..]);
    app.sigint.queue_v5(sigint::KIND_RDS2, freq, st.rssi as i16, st.pi, app.now / 1000, st.gps, st.lat, st.lon, extra2);
}

fn tri_tick(app: &mut App, live: &LiveAll, s: &SigScan) {
    let slot = app.active;
    let f = app.v5.tri_freq;
    if !app.sigint_tuned || live.slots[slot as usize].freq != f {
        tune(app, slot, f);
        return;
    }
    if s.paused || !app.gps_ok || app.now.wrapping_sub(s.since) < 2_000 {
        return;
    }
    let rssi = live.slots[slot as usize].rssi_raw;
    app.v5.note_read(Reading { lat: app.gps_lat, lon: app.gps_lon, rssi });
    app.sigint.queue_v5(sigint::KIND_TRI, f, rssi, 0, app.now / 1000, true, app.gps_lat, app.gps_lon, [0; 6]);
}

fn bear_tick(app: &mut App, live: &LiveAll) {
    let slot = app.active;
    let f = app.v5.tri_freq;
    if !app.sigint_tuned || live.slots[slot as usize].freq != f {
        tune(app, slot, f);
        return;
    }
    if app.v5.sweep_at == 0 {
        return;
    }
    let rssi = live.slots[slot as usize].rssi_raw;
    if rssi > app.v5.peak {
        app.v5.peak = rssi;
    }
    if app.now.wrapping_sub(app.v5.sweep_at) < 4_000 {
        return;
    }
    let gps = app.gps_ok;
    let heading = app.v5.heading;
    let peak = app.v5.peak;
    app.v5.note_bear(Bearing {
        deg: heading,
        rssi: peak,
        lat: app.gps_lat,
        lon: app.gps_lon,
    });
    app.sigint.queue_v5(sigint::KIND_BEAR, f, app.v5.peak, app.v5.heading, app.now / 1000, gps, app.gps_lat, app.gps_lon, [0; 6]);
    app.v5.sweep_at = 0;
}

fn watch_tick(app: &mut App, live: &LiveAll, freq: Freq10, kind: u8) {
    let slot = app.active;
    if !app.sigint_tuned || live.slots[slot as usize].freq != freq {
        tune(app, slot, freq);
        app.v5.sweep_at = app.now;
        return;
    }
    if app.now.wrapping_sub(app.v5.sweep_at) < 400 {
        return;
    }
    app.v5.sweep_at = app.now;
    let rssi = live.slots[slot as usize].rssi_raw;
    if rssi < -90 {
        return;
    }
    let gps = app.prefs.gps_log && app.gps_ok;
    app.sigint.queue_v5(kind, freq, rssi, 0, app.now / 1000, gps, app.gps_lat, app.gps_lon, [0; 6]);
    if kind == sigint::KIND_DSC {
        app.v5.dsc_heard = true;
        app.v5.night_dsc = app.v5.night_dsc.saturating_add(1);
        app.show_toast(b"DSC watch", b"Ch 70 activity", true);
    } else {
        app.v5.lora_heard = true;
        app.v5.night_lora = app.v5.night_lora.saturating_add(1);
    }
    app.out.push(RadioCmd::Chime { sound: app.aprs.sound.max(1), level: app.set.msg_level() });
}

fn lora_tick(app: &mut App, live: &LiveAll) {
    let (_, freq) = lookout5::lora_preset(app.v5.lora_sel);
    if !ferrite_core::freq::receivable(freq) {
        return;
    }
    watch_tick(app, live, freq, sigint::KIND_LORA);
}

fn night_tick(app: &mut App, live: &LiveAll) {
    // Overnight keeps the activity sweep. Hits already land in the log; count them here.
    let n = app.sigint.len() as u16;
    if n > app.v5.night_hits {
        app.v5.night_hits = n;
    }
    let _ = live;
}

fn tune(app: &mut App, slot: u8, freq: Freq10) {
    if app.sigint_hold.is_none() {
        app.sigint_hold = Some((slot, app.slot(slot).freq(), app.slot(slot).cfg().mode));
    }
    app.out.push(RadioCmd::Scan { slot, on: false });
    app.out.push(RadioCmd::TuneSlot { slot, freq });
    app.sigint_tuned = true;
}

fn save_repeater(app: &mut App, store: &impl ChannelStore) {
    let Some(hit) = app.sigint.get(0) else {
        app.show_toast(b"Repeater", b"no hit yet", false);
        return;
    };
    let Some(off) = lookout5::repeater_offset(hit.freq) else {
        app.show_toast(b"Repeater", b"not a repeater output", false);
        return;
    };
    let tx = (hit.freq as i32 + off) as Freq10;
    let mut num = None;
    for n in 1..200u16 {
        if store.get(n).is_none() {
            num = Some(n);
            break;
        }
    }
    let Some(num) = num else {
        app.show_toast(b"Repeater", b"no free memory", false);
        return;
    };
    let mut name = [0u8; 16];
    let label: &[u8] = if hit.tone == 0 { b"no tone heard" } else { b"repeater" };
    name[..label.len()].copy_from_slice(label);
    let mut cfg = DEFAULT_CFG;
    cfg.offset = off;
    cfg.rx_tone = hit.tone;
    cfg.tx_tone = hit.tone;
    let mut flags = 0u8;
    if hit.tone == 0 || !lookout5::ham_tx(tx) {
        flags |= FLAG_RX_ONLY;
    }
    let ch = Channel { num, zone: NO_ZONE, rx: hit.freq, name, cfg, flags, tones: 0 };
    app.write(crate::chan::ChanWrite::Put { ch, from: None });
    if hit.tone == 0 {
        app.show_toast(b"Repeater", b"no tone heard", false);
    } else {
        app.show_toast(b"Repeater", b"saved", false);
    }
}

/// Draw a v5 page.
pub fn draw(app: &App, lcd: &mut impl Panel, s: SigScan, live: &LiveAll) {
    if app.v5.dark {
        lcd.fill(0, 0, W, 320, 0);
        return;
    }
    match s.page {
        24 => draw_tools(lcd, s),
        25 => draw_survey(app, lcd, s.sel),
        26 => draw_station(app, lcd, s),
        27 => draw_tri(app, lcd, live),
        28 => draw_bear(app, lcd),
        29 => draw_dsc(app, lcd, live),
        30 => draw_rpt(app, lcd),
        31 => draw_night(app, lcd),
        32 => draw_morning(app, lcd),
        33 => draw_lora(app, lcd, live),
        38 => draw_unattended(app, lcd, s.sel),
        _ => {}
    }
}

fn title(lcd: &mut impl Panel, text: &[u8]) {
    w::field(lcd, 8, W - 16, 24, 44, 40, text, &w::st(&BODY_B, TEXT, BG, Align::Left));
}

fn line(lcd: &mut impl Panel, y: i32, text: &[u8]) {
    w::field(lcd, 8, W - 16, y, y + 18, y + 14, text, &w::st(&BODY, TEXT, BG, Align::Left));
}

fn draw_tools(lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Lookout tools");
    let visible = 8usize;
    let first = (s.sel as usize).saturating_sub(visible - 1);
    for (row, name) in TOOLS.iter().enumerate().skip(first).take(visible) {
        let y = 48 + (row - first) as i32 * 22;
        let color = if row as u16 == s.sel { BLUE } else { TEXT };
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, name, &w::st(&BODY, color, BG, Align::Left));
    }
}

fn unattended_change(app: &mut App, sel: u16, up: bool) {
    match sel {
        1 => app.prefs.scan_wx = !app.prefs.scan_wx,
        2 => app.prefs.listen_dark = !app.prefs.listen_dark,
        3 => app.prefs.unattended_boot = !app.prefs.unattended_boot,
        4 => {
            let v = app.prefs.unattended_dwell_s;
            app.prefs.unattended_dwell_s = if up { (v + 5).min(120) } else { v.saturating_sub(5).max(5) };
        }
        5 => {
            let v = app.prefs.unattended_batt;
            app.prefs.unattended_batt = if up { (v + 5).min(50) } else { v.saturating_sub(5).max(5) };
        }
        6 => app.prefs.unattended_duty = !app.prefs.unattended_duty,
        7 => app.prefs.unattended_screen = !app.prefs.unattended_screen,
        8 => app.prefs.unattended_dim = !app.prefs.unattended_dim,
        _ => return,
    }
    app.prefs.dirty = true;
}

fn draw_unattended(app: &App, lcd: &mut impl Panel, sel: u16) {
    title(lcd, b"Unattended");
    let mut dwell = Buf::<8>::new();
    let _ = uwrite!(dwell, "{} s", app.prefs.unattended_dwell_s);
    let mut batt = Buf::<8>::new();
    let _ = uwrite!(batt, "{}%", app.prefs.unattended_batt);
    let rows = [
        (b"Start".as_slice(), b"OK".as_slice()),
        (b"Scan WX".as_slice(), if app.prefs.scan_wx { b"On".as_slice() } else { b"Off".as_slice() }),
        (b"Listen dark".as_slice(), if app.prefs.listen_dark { b"On".as_slice() } else { b"Off".as_slice() }),
        (b"Power-up".as_slice(), if app.prefs.unattended_boot { b"On".as_slice() } else { b"Off".as_slice() }),
        (b"Dwell".as_slice(), dwell.as_bytes()),
        (b"Stop at".as_slice(), batt.as_bytes()),
        (b"Duty".as_slice(), if app.prefs.unattended_duty { b"On".as_slice() } else { b"Off".as_slice() }),
        (b"Screen on".as_slice(), if app.prefs.unattended_screen { b"On".as_slice() } else { b"Off".as_slice() }),
        (b"Dim".as_slice(), if app.prefs.unattended_dim { b"On".as_slice() } else { b"Off".as_slice() }),
    ];
    let visible = 7usize;
    let first = (sel as usize).saturating_sub(visible - 1);
    for (i, (name, val)) in rows.iter().enumerate().skip(first).take(visible) {
        let y = 46 + (i - first) as i32 * 26;
        let color = if sel as usize == i { BLUE } else { TEXT };
        w::field(lcd, 8, 140, y, y + 22, y + 16, name, &w::st(&BODY, color, BG, Align::Left));
        w::field(lcd, 148, 84, y, y + 22, y + 16, val, &w::st(&BODY, color, BG, Align::Left));
    }
    if app.store_ro {
        line(lcd, 270, b"Bring-up: not saved");
    }
}

fn draw_survey(app: &App, lcd: &mut impl Panel, sel: u16) {
    title(lcd, b"RDS survey");
    let mut b = Buf::<28>::new();
    if app.v5.survey_on {
        let khz = app.v5.survey_khz;
        let _ = uwrite!(b, "{}.{}  {} st", khz / 100, khz % 100, app.v5.station_n);
    } else if app.v5.survey_khz > 10_790 {
        let _ = uwrite!(b, "Done  {} stations", app.v5.station_n);
    } else {
        let _ = uwrite!(b, "{} stations  OK start", app.v5.station_n);
    }
    line(lcd, 50, b.as_bytes());
    for (i, st) in app.v5.stations.iter().take(app.v5.station_n.min(6) as usize).enumerate() {
        let mut row = Buf::<28>::new();
        let _ = uwrite!(row, "{}.{} ", st.freq / 100, st.freq % 100);
        row.push(&st.ps);
        if st.hd {
            row.push(b" HD?");
        }
        let y = 74 + i as i32 * 20;
        if app.v5.survey_pick && i as u16 == sel {
            w::field(lcd, 8, W - 16, y, y + 18, y + 14, row.as_bytes(), &w::st(&BODY, BLUE, BG, Align::Left));
        } else {
            line(lcd, y, row.as_bytes());
        }
    }
    line(lcd, 210, b"HD flag is a hint only");
}

fn draw_station(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"RDS station");
    let Some(st) = app.v5.stations.get(s.sel as usize).copied().filter(|_| s.sel < app.v5.station_n as u16) else {
        line(lcd, 60, b"No station");
        return;
    };
    line(lcd, 52, &st.ps);
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "PI {}  PTY {}", st.pi, st.pty);
    line(lcd, 76, b.as_bytes());
    let n = st.rt.iter().position(|&c| c == 0).unwrap_or(st.rt.len());
    line(lcd, 100, &st.rt[..n]);
    line(lcd, 160, if st.hd { b"HD likely: unconfirmed" } else { b"No HD sideband hint" });
    line(lcd, 184, if st.gps { b"GPS stamped" } else { b"No GPS fix" });
}

fn draw_tri(app: &App, lcd: &mut impl Panel, live: &LiveAll) {
    title(lcd, b"Triangulate");
    let b = freq_mhz(app.v5.tri_freq);
    line(lcd, 50, b.as_bytes());
    let rssi = live.slots[app.active as usize].rssi_raw;
    let mut r = Buf::<28>::new();
    let _ = uwrite!(r, "RSSI {}  n {}", rssi, app.v5.read_n);
    line(lcd, 74, r.as_bytes());
    if let Some((lat, lon, rad)) = lookout5::estimate(&app.v5.reads[..app.v5.read_n as usize]) {
        let mut e = Buf::<28>::new();
        let _ = uwrite!(e, "est radius {} m", rad);
        line(lcd, 100, e.as_bytes());
        let cov = lookout5::coverage(&app.v5.reads[..app.v5.read_n as usize], lat, lon);
        let mut c = Buf::<28>::new();
        let _ = uwrite!(c, "directions {}/8", cov);
        line(lcd, 124, c.as_bytes());
        let _ = lon;
    } else {
        line(lcd, 100, b"Need a GPS fix");
    }
    line(lcd, 160, b"Rough centre, not a fix");
    line(lcd, 184, b"OK starts logging");
}

fn draw_bear(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"Yagi bearing");
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "Heading {}", app.v5.heading);
    line(lcd, 52, b.as_bytes());
    let mut p = Buf::<28>::new();
    let _ = uwrite!(p, "Peak {}  n {}", app.v5.peak, app.v5.bear_n);
    line(lcd, 76, p.as_bytes());
    if app.v5.bear_n >= 2 {
        if let Some((lat, lon)) = lookout5::intersect(app.v5.bears[0], app.v5.bears[1]) {
            line(lcd, 110, b"Bearings cross");
            let _ = (lat, lon);
        } else {
            line(lcd, 110, b"Bearings do not cross");
        }
    } else {
        line(lcd, 110, b"OK sweep for peak");
    }
    line(lcd, 150, b"Body shields the peak");
    line(lcd, 174, b"Left/Right sets heading");
}

fn draw_dsc(app: &App, lcd: &mut impl Panel, live: &LiveAll) {
    title(lcd, b"DSC watch");
    line(lcd, 52, b"156.525 Ch 70");
    line(lcd, 76, b"Activity only");
    line(lcd, 100, b"No MMSI decode here");
    let rssi = live.slots[app.active as usize].rssi_raw;
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "RSSI {}", rssi);
    line(lcd, 128, b.as_bytes());
    line(lcd, 156, if app.v5.dsc_heard { b"Activity heard" } else { b"Listening" });
    line(lcd, 184, b"Never transmit marine");
}

fn draw_rpt(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"Repeater save");
    if let Some(hit) = app.sigint.get(0) {
        line(lcd, 52, w::freq3(hit.freq).as_bytes());
        if lookout5::repeater_offset(hit.freq).is_some() {
            line(lcd, 76, b"Standard offset");
        } else {
            line(lcd, 76, b"Not a repeater output");
        }
        line(lcd, 100, if hit.tone == 0 { b"no tone heard" } else { b"Tone from the hit" });
    } else {
        line(lcd, 52, b"Scan a repeater first");
    }
    line(lcd, 140, b"OK saves receive memory");
    line(lcd, 164, b"Full image writes flash");
}

fn draw_night(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"Overnight watch");
    line(lcd, 56, b"Screen off, log only");
    line(lcd, 80, b"Receive only");
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "Hits {}", app.sigint.len());
    line(lcd, 110, b.as_bytes());
    line(lcd, 150, b"OK starts the watch");
    line(lcd, 174, b"Any key shows summary");
}

fn draw_morning(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"Morning summary");
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "Log rows {}", app.sigint.len());
    line(lcd, 56, b.as_bytes());
    let mut d = Buf::<28>::new();
    let _ = uwrite!(d, "DSC alerts {}", app.v5.night_dsc);
    line(lcd, 80, d.as_bytes());
    let mut l = Buf::<28>::new();
    let _ = uwrite!(l, "900 MHz bursts {}", app.v5.night_lora);
    line(lcd, 104, l.as_bytes());
    line(lcd, 140, b"GPS stamps stay in log");
}

fn draw_lora(app: &App, lcd: &mut impl Panel, live: &LiveAll) {
    title(lcd, b"LoRa watch");
    let (name, freq) = lookout5::lora_preset(app.v5.lora_sel);
    if !ferrite_core::freq::receivable(freq) {
        line(lcd, 56, b"Cannot hear 902-928");
        line(lcd, 80, b"Watch skipped");
        return;
    }
    let mut preset = Buf::<28>::new();
    let mhz = freq / 100_000;
    let khz = (freq / 100) % 1000;
    let _ = uwrite!(preset, "{} {}.{}", name, mhz, khz);
    line(lcd, 52, preset.as_bytes());
    line(lcd, 76, b"Left/Right preset");
    line(lcd, 100, b"Activity only, untested");
    let rssi = live.slots[app.active as usize].rssi_raw;
    let mut b = Buf::<28>::new();
    let _ = uwrite!(b, "RSSI {}", rssi);
    line(lcd, 128, b.as_bytes());
    line(lcd, 156, if app.v5.lora_heard { b"Burst heard" } else { b"Listening" });
}

fn freq_mhz(f: Freq10) -> Buf<16> {
    let mut b = Buf::new();
    let mhz = f / 100_000;
    let khz = (f / 100) % 1000;
    let _ = uwrite!(b, "{}.{}", mhz, khz);
    b
}
