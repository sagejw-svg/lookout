//! Unattended watch: the radio scans and identifies what it hears with nobody at the keys.
//! Receive only. A long BACK ends the watch. The dark screen stays silent unless Listen dark is on.

use super::sigint::{self, SigScan};
use crate::screens::Screen;
use crate::App;
use ferrite_core::freq::{mhz, Freq10};
use ferrite_core::keys::Key;
use ferrite_core::lookout5;
use ferrite_core::msg::{BroadcastCmd, LiveAll, RadioCmd};
use ferrite_core::places;
use ferrite_core::sigint as log;
use ferrite_ui::fonts::{BODY, BODY_B};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

/// Steps in one rotation. NOAA is skipped when Scan WX is off.
pub const STEPS: u8 = 8;
const SEEN: usize = 24;
const TOP: usize = 6;

/// Runtime kept off the App so the UI task stack and the App size stay small.
#[derive(Clone, Copy)]
pub struct Run {
    pub on: bool,
    pub step: u8,
    pub since: u32,
    pub hits: u16,
    pub fresh: u16,
    pub alerts: u16,
    pub bands: [u16; 12],
    pub top_f: [Freq10; TOP],
    pub top_r: [i16; TOP],
    pub top_s: [u16; TOP],
    pub seen: [Freq10; SEEN],
    pub seen_n: u8,
    pub learned: bool,
    pub led_until: u32,
    pub count: u8,
    pub count_at: u32,
    pub paused_until: u32,
    pub why: u8,
    pub open_f: Freq10,
    pub open_at: u32,
    pub wake: bool,
    /// Summary OK asked to restart. The next OK confirms. BACK still exits.
    pub restart_ask: bool,
    /// Summary lists the highest hit count first. Off lists the longest open time first.
    pub sort_count: bool,
}

impl Run {
    pub const fn new() -> Self {
        Run {
            on: false,
            step: 0,
            since: 0,
            hits: 0,
            fresh: 0,
            alerts: 0,
            bands: [0; 12],
            top_f: [0; TOP],
            top_r: [-127; TOP],
            top_s: [0; TOP],
            seen: [0; SEEN],
            seen_n: 0,
            learned: false,
            led_until: 0,
            count: 0,
            count_at: 0,
            paused_until: 0,
            why: 0,
            open_f: 0,
            open_at: 0,
            wake: false,
            restart_ask: false,
            sort_count: true,
        }
    }
}

pub fn run(app: &App) -> &Run {
    &app.unattended
}

fn run_mut(app: &mut App) -> &mut Run {
    &mut app.unattended
}

/// True while the dark watch is running and a new signal should blink the LED.
pub fn led_blink(app: &App, now: u32) -> bool {
    let r = run(app);
    r.on && r.led_until != 0 && now < r.led_until && (now / 200) % 2 == 0
}

pub fn arm_countdown(app: &mut App) {
    if !app.prefs.unattended_boot || app.safe_boot || run(app).on || run(app).count != 0 {
        return;
    }
    if !matches!(app.screen, Screen::Home) {
        return;
    }
    let now = app.now;
    let r = run_mut(app);
    r.count = 3;
    r.count_at = now;
    app.screen = sigint::open_page(app, 43);
}

pub fn cancel_countdown(app: &mut App) {
    run_mut(app).count = 0;
    app.go_home();
}

pub fn start(app: &mut App) {
    let boot = app.prefs.unattended_boot;
    let _ = boot;
    *run_mut(app) = Run::new();
    let now = app.now;
    let r = run_mut(app);
    r.on = true;
    r.since = now;
    app.v5.dark = !app.prefs.unattended_screen;
    enter(app, 0);
}

pub fn stop(app: &mut App, why: u8) {
    close_open(app);
    let r = run_mut(app);
    r.on = false;
    r.why = why;
    r.count = 0;
    r.wake = false;
    app.v5.dark = false;
    app.v5.survey_on = false;
    app.out.push(RadioCmd::Broadcast(BroadcastCmd::Off));
    app.out.push(RadioCmd::SiQuiet(false));
    app.out.push(RadioCmd::Scan { slot: app.active, on: false });
    app.out.push(RadioCmd::Counter(false));
    let mut s = match app.screen {
        Screen::ScanSig(s) => s,
        _ => match sigint::open_page(app, 40) {
            Screen::ScanSig(s) => s,
            _ => return,
        },
    };
    s.page = 40;
    s.sel = 0;
    app.screen = Screen::ScanSig(s);
}

/// A SAME or DSC alert jumps the rotation.
pub fn interrupt(app: &mut App, freq: Freq10, rssi: i16) {
    if !run(app).on {
        return;
    }
    note(app, freq, rssi, true);
    let now = app.now;
    run_mut(app).since = now;
    run_mut(app).led_until = now.wrapping_add(4_000);
}

fn dwell_ms(app: &App) -> u32 {
    app.prefs.unattended_dwell_s.max(5) as u32 * 1000
}

fn enter(app: &mut App, step: u8) {
    let mut step = step % STEPS;
    if step == 4 && !app.prefs.scan_wx {
        step = 5;
    }
    {
        let now = app.now;
        let r = run_mut(app);
        r.step = step;
        r.since = now;
        r.paused_until = 0;
        r.wake = false;
    }
    app.sigint_tuned = false;
    app.v5.survey_on = false;
    // Off before the quiet flag drops, so the survey cannot unmute on the way out.
    app.out.push(RadioCmd::Broadcast(BroadcastCmd::Off));
    app.out.push(RadioCmd::SiQuiet(false));
    app.out.push(RadioCmd::Scan { slot: app.active, on: false });
    app.out.push(RadioCmd::Counter(false));
    let page = match step {
        0 | 7 => 0,
        1 => 21,
        2 => 33,
        3 => 29,
        6 => 25,
        _ => 39,
    };
    let mut s = match sigint::open_page(app, page) {
        Screen::ScanSig(s) => s,
        _ => return,
    };
    if step == 0 {
        s.profile = 0;
        app.sigint.profile = 0;
    } else if step == 7 {
        s.profile = 2;
        app.sigint.profile = 2;
    }
    if step == 6 {
        app.v5.survey_on = true;
        app.v5.survey_khz = 8810;
        app.v5.survey_phase = 0;
        app.v5.station_n = 0;
        app.v5.sweep_at = u32::MAX;
        // RDS still needs the SI4732 tuned. The speaker stays shut, Listen dark or not.
        app.out.push(RadioCmd::SiQuiet(true));
    }
    if step == 2 {
        app.v5.lora_sel = (app.v5.lora_sel + 1) % lookout5::LORA_PRESETS.len() as u8;
        app.v5.lora_heard = false;
    }
    if step == 4 {
        app.out.push(RadioCmd::Same(true));
    }
    app.v5.dark = !app.prefs.unattended_screen;
    app.screen = Screen::ScanSig(s);
}

fn band_of(freq: Freq10) -> usize {
    match freq / 100_000 {
        1624..=1625 => 0,
        1560..=1579 => 1,
        4620..=4679 => 2,
        1510..=1549 => 3,
        1440..=1480 => 4,
        2220..=2250 => 5,
        4200..=4500 => 6,
        1080..=1369 => 7,
        500..=540 => 8,
        9020..=9280 => 11,
        _ => 9,
    }
}

fn known(app: &App, freq: Freq10) -> bool {
    let r = run(app);
    r.seen[..r.seen_n as usize].iter().any(|&f| f.abs_diff(freq) <= 500)
}

fn remember(app: &mut App, freq: Freq10) {
    let r = run_mut(app);
    if r.seen[..r.seen_n as usize].iter().any(|&f| f.abs_diff(freq) <= 500) {
        return;
    }
    if (r.seen_n as usize) < SEEN {
        r.seen[r.seen_n as usize] = freq;
        r.seen_n += 1;
    } else {
        r.seen.copy_within(1.., 0);
        r.seen[SEEN - 1] = freq;
    }
}

fn close_open(app: &mut App) {
    let r = run(app);
    if r.open_f == 0 {
        return;
    }
    let secs = app.now.wrapping_sub(r.open_at) / 1000;
    let freq = r.open_f;
    let r = run_mut(app);
    if let Some(i) = r.top_f.iter().position(|&f| f.abs_diff(freq) <= 500) {
        r.top_s[i] = r.top_s[i].saturating_add(secs.min(u16::MAX as u32) as u16);
    }
    r.open_f = 0;
    app.sigint.add_open(freq, secs);
}

fn note(app: &mut App, freq: Freq10, rssi: i16, alert: bool) {
    if freq == 0 {
        return;
    }
    if run(app).open_f != 0 && run(app).open_f.abs_diff(freq) > 500 {
        close_open(app);
    }
    let fresh = run(app).learned && !known(app, freq);
    let already = known(app, freq);
    remember(app, freq);
    let first = run(app).open_f.abs_diff(freq) > 500;
    {
        let now = app.now;
        let r = run_mut(app);
        if first {
            r.hits = r.hits.saturating_add(1);
            r.open_f = freq;
            r.open_at = now;
            let b = band_of(freq);
            r.bands[b] = r.bands[b].saturating_add(1);
        }
        if fresh {
            r.fresh = r.fresh.saturating_add(1);
            r.led_until = now.wrapping_add(2_000);
        }
        if alert {
            r.alerts = r.alerts.saturating_add(1);
            r.led_until = now.wrapping_add(4_000);
        }
        if let Some(i) = r.top_f.iter().position(|&f| f == 0 || f.abs_diff(freq) <= 500) {
            if r.top_f[i] == 0 || rssi >= r.top_r[i] {
                r.top_f[i] = freq;
                r.top_r[i] = rssi;
            }
        } else if let Some(i) = (0..TOP).min_by_key(|&i| r.top_r[i]) {
            if rssi > r.top_r[i] {
                r.top_f[i] = freq;
                r.top_r[i] = rssi;
            }
        }
    }
    if first || alert {
        let kind = if alert { log::KIND_SAME } else { log::KIND_HIT };
        app.lookout_hear(kind, freq, rssi);
        if let Some(ev) = app.sigint.pending.get_mut(app.sigint.pending_n.saturating_sub(1) as usize) {
            // extra[0] marks a new signal after the baseline pass. extra[1..3] is the open duration, filled when it ends.
            ev.extra[0] = fresh as u8;
            let _ = already;
        }
    }
}

/// Called from the scanner tick while the countdown or the watch is on.
pub fn supervise(app: &mut App, live: &LiveAll) {
    if run(app).count != 0 {
        if app.now.wrapping_sub(run(app).count_at) >= 1_000 {
            let left = run(app).count.saturating_sub(1);
            let now = app.now;
            run_mut(app).count_at = now;
            run_mut(app).count = left;
            if left == 0 {
                start(app);
            }
        }
        return;
    }
    if !run(app).on {
        return;
    }
    // Summary is up. The watch waits until OK confirms a restart, or BACK exits.
    if run(app).wake {
        return;
    }
    let batt = app.batt_pct();
    if batt != 255 && batt <= app.prefs.unattended_batt {
        stop(app, 1);
        return;
    }
    let slot = app.active;
    let lv = live.slots[slot as usize];
    if lv.squelch_open || lv.carrier {
        let wx = app.prefs.scan_wx && (162_400_000..=162_550_000).contains(&lv.freq);
        let strong = lv.rssi_raw > -75;
        note(app, lv.freq, lv.rssi_raw, false);
        if strong || wx && lv.rssi_raw > -70 {
            let now = app.now;
            run_mut(app).since = now;
        }
    } else if run(app).open_f != 0 {
        close_open(app);
    }
    if app.v5.dsc_heard && run(app).step == 3 {
        interrupt(app, lookout5::DSC_FREQ, lv.rssi_raw);
        app.v5.dsc_heard = false;
    }
    if !run(app).learned && run(app).step == 0 && app.now.wrapping_sub(run(app).since) >= dwell_ms(app) {
        run_mut(app).learned = true;
    }
    if app.prefs.unattended_duty && run(app).paused_until == 0 && app.now.wrapping_sub(run(app).since) >= dwell_ms(app) {
        let pause = app.now.wrapping_add(dwell_ms(app) / 2);
        run_mut(app).paused_until = pause;
        app.out.push(RadioCmd::Scan { slot, on: false });
        return;
    }
    if run(app).paused_until != 0 {
        if app.now < run(app).paused_until {
            return;
        }
        let next = run(app).step.wrapping_add(1);
        enter(app, next);
        return;
    }
    if app.now.wrapping_sub(run(app).since) >= dwell_ms(app) {
        let next = run(app).step.wrapping_add(1);
        enter(app, next);
        return;
    }
    if matches!(run(app).step, 4 | 5) {
        let freq = if run(app).step == 4 { mhz(162) + 550_000 } else { mhz(144) + 390_000 };
        if !app.sigint_tuned || lv.freq != freq {
            app.out.push(RadioCmd::Scan { slot, on: false });
            app.out.push(RadioCmd::TuneSlot { slot, freq });
            app.sigint_tuned = true;
        }
    }
}

pub fn key(s: SigScan, app: &mut App, key: Key, long: bool) -> SigScan {
    if s.page == 43 || run(app).count != 0 {
        cancel_countdown(app);
        return s;
    }
    if long && key == Key::Exit && run(app).on {
        stop(app, 0);
        return match app.screen {
            Screen::ScanSig(s) => s,
            _ => s,
        };
    }
    // A tap wakes the summary. Hold BACK is handled above, from the dark screen and the lit one.
    if run(app).on && !run(app).wake && (app.v5.dark || app.prefs.unattended_screen) {
        app.v5.dark = false;
        run_mut(app).wake = true;
        run_mut(app).restart_ask = false;
        app.out.push(RadioCmd::Scan { slot: app.active, on: false });
        let mut s = s;
        s.page = 40;
        return s;
    }
    let mut s = s;
    match key {
        Key::Exit | Key::Up if s.page == 40 => {
            if run(app).on {
                stop(app, 0);
            }
            s.page = 38;
            s.sel = 0;
        }
        Key::Left | Key::Right if s.page == 40 && !run(app).restart_ask => {
            let next = !run(app).sort_count;
            run_mut(app).sort_count = next;
        }
        Key::Digit(3) if s.page == 40 && !long && !run(app).restart_ask => {
            app.sigint.reset_counts();
            app.show_toast(b"Counts reset", b"frequencies kept", false);
        }
        Key::Menu if s.page == 40 && run(app).restart_ask => start(app),
        Key::Menu if s.page == 40 => run_mut(app).restart_ask = true,
        _ => {}
    }
    // While the watch is on, enter() may have moved the page. After Exit, keep the page this key chose.
    if run(app).on {
        return match app.screen {
            Screen::ScanSig(now) => now,
            _ => s,
        };
    }
    s
}

pub fn draw(app: &App, lcd: &mut impl Panel, s: SigScan, _freq: Freq10, _rssi: i16) {
    if s.page == 43 {
        title(lcd, b"Unattended");
        let mut b = Buf::<24>::new();
        let n = run(app).count.max(1);
        let _ = uwrite!(b, "Starting in {}", n);
        line(lcd, 80, b.as_bytes());
        line(lcd, 120, b"Any key cancels");
        line(lcd, 150, b"Receive only");
        line(lcd, 180, b"Long BACK ends it");
        return;
    }
    if s.page == 39 {
        title(lcd, if run(app).step == 4 { b"NOAA watch" } else { b"APRS watch" });
        line(lcd, 60, b"Receive only");
        return;
    }
    if s.page == 40 {
        lcd.fill(0, 44, W, w::HINT_Y - 44, BG);
        title(lcd, b"Unattended summary");
        let r = run(app);
        if r.restart_ask {
            line(lcd, 80, b"Restart the watch?");
            line(lcd, 120, b"OK confirms");
            line(lcd, 160, b"BACK Exit");
            return;
        }
        let mut b = Buf::<32>::new();
        let _ = uwrite!(b, "Hits {} new {}  {}", r.hits, r.fresh, if r.sort_count { "count" } else { "time" });
        line(lcd, 48, b.as_bytes());
        let mut a = Buf::<28>::new();
        let _ = uwrite!(a, "Alerts {}", r.alerts);
        line(lcd, 68, a.as_bytes());
        if app.store_ro {
            line(lcd, 88, b"Not saved: bringup build");
        } else if r.why == 1 {
            line(lcd, 88, b"Stopped: low battery");
        } else {
            line(lcd, 88, if r.sort_count { b"By count" } else { b"By time" });
        }
        let mut y = 108;
        let mut prev = None;
        for _ in 0..4 {
            let Some(row) = next_row(app, r.sort_count, prev) else {
                break;
            };
            let mut text = Buf::<40>::new();
            text.push(w::freq3(row.freq).as_bytes());
            text.push(b" ");
            text.push(places::shown(app.prefs.pack, row.freq).as_bytes());
            let _ = uwrite!(text, " x{} {}s", row.count, row.open_s);
            line(lcd, y, text.as_bytes());
            y += 22;
            prev = Some(row);
        }
        line(lcd, 214, b"Left/Right sort");
        line(lcd, 232, b"3 resets counts");
        // The footer already says BACK Exit. This line stays above the extra hint row.
        line(lcd, 250, b"OK Restart");
    }
}

#[derive(Clone, Copy)]
struct Row {
    freq: Freq10,
    count: u16,
    open_s: u32,
}

fn row_of(app: &App, freq: Freq10) -> Option<Row> {
    if freq == 0 || band_edge(freq) {
        return None;
    }
    let r = run(app);
    let session = r
        .top_f
        .iter()
        .position(|&f| f.abs_diff(freq) <= 500)
        .map(|i| r.top_s[i] as u32)
        .unwrap_or(0);
    let logged = app.sigint.find(freq);
    let open_s = logged.map(|h| h.open_s).unwrap_or(0).max(session);
    if open_s == 0 {
        return None;
    }
    Some(Row {
        freq,
        count: logged.map(|h| h.count).unwrap_or(1),
        open_s,
    })
}

fn ahead(a: Row, b: Row, by_count: bool) -> bool {
    let ord = if by_count {
        b.count.cmp(&a.count).then(b.open_s.cmp(&a.open_s))
    } else {
        b.open_s.cmp(&a.open_s).then(b.count.cmp(&a.count))
    };
    ord.then(a.freq.cmp(&b.freq)) == core::cmp::Ordering::Less
}

/// The next summary row after `prev`, highest count or longest open time first.
fn next_row(app: &App, by_count: bool, prev: Option<Row>) -> Option<Row> {
    let r = run(app);
    let mut best = None;
    for &freq in r.seen[..r.seen_n as usize].iter().chain(r.top_f.iter()) {
        let Some(row) = row_of(app, freq) else {
            continue;
        };
        if prev.is_some_and(|p| !ahead(p, row, by_count)) {
            continue;
        }
        if best.is_none_or(|b| ahead(row, b, by_count)) {
            best = Some(row);
        }
    }
    best
}

/// Sweep starts and ends. A hit parked on 50.000 or 108.000 is the scan edge, not a station.
fn band_edge(f: Freq10) -> bool {
    const EDGES: [Freq10; 22] = [
        mhz(50),
        mhz(54),
        mhz(108),
        mhz(137),
        mhz(144),
        mhz(148),
        mhz(150) + 80_000,
        mhz(174),
        mhz(222),
        mhz(225),
        mhz(420),
        mhz(450),
        mhz(470),
        mhz(769),
        mhz(775),
        mhz(799),
        mhz(806),
        mhz(824),
        mhz(851),
        mhz(869),
        mhz(902),
        mhz(928),
    ];
    EDGES.iter().any(|&e| f.abs_diff(e) <= 2_500)
}

/// Lit watch: the rotation, the dwell left, the live level, and the latest hits.
pub fn draw_live(app: &App, lcd: &mut impl Panel, freq: Freq10, rssi: i16) {
    let r = run(app);
    lcd.fill(0, 20, W, w::HINT_Y - 21, BG);
    title(lcd, b"Unattended");
    line(lcd, 48, step_name(r.step));
    let mut f = Buf::<28>::new();
    f.push(w::freq3(freq).as_bytes());
    let _ = uwrite!(f, "  {} dBm", rssi);
    line(lcd, 68, f.as_bytes());
    let dwell = dwell_ms(app);
    let gone = app.now.wrapping_sub(r.since);
    let left = dwell.saturating_sub(gone) / 1000;
    let mut d = Buf::<20>::new();
    let _ = uwrite!(d, "Dwell {} s", left);
    line(lcd, 88, d.as_bytes());
    let mut c = Buf::<28>::new();
    let _ = uwrite!(c, "Hits {} new {} al {}", r.hits, r.fresh, r.alerts);
    line(lcd, 108, c.as_bytes());
    let n = r.seen_n as usize;
    let show = n.min(4);
    for i in 0..show {
        let hit = r.seen[n - show + i];
        line(lcd, 132 + i as i32 * 18, w::freq3(hit).as_bytes());
    }
    line(lcd, 250, b"Hold BACK: Exit");
}

fn title(lcd: &mut impl Panel, text: &[u8]) {
    w::field(lcd, 8, W - 16, 24, 44, 40, text, &w::st(&BODY_B, TEXT, BG, Align::Left));
}

fn line(lcd: &mut impl Panel, y: i32, text: &[u8]) {
    w::field(lcd, 8, W - 16, y, y + 18, y + 14, text, &w::st(&BODY, TEXT, BG, Align::Left));
}

pub fn step_name(step: u8) -> &'static [u8] {
    match step {
        0 => b"Scan",
        1 => b"Close Call",
        2 => b"LoRa",
        3 => b"DSC",
        4 => b"NOAA",
        5 => b"APRS",
        6 => b"RDS",
        _ => b"Repeaters",
    }
}
