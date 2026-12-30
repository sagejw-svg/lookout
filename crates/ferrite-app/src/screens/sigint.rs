//! Activity scanner (MENU 0 4 9): profile sweeps, priority checks, labeled hits, and the log views.
//! Receive only: PTT on this screen never keys. A frequency that is not already in the log beeps and wakes
//! the screen.

use super::shared::*;
use super::{Cx, Hints, View};
use crate::chan::ChannelStore;
use crate::hints;
use crate::keys::{KeyEvent, Press};
use crate::{App, Screen};
use ferrite_core::freq::Freq10;
use ferrite_core::keys::Key;
use ferrite_core::msg::{LiveAll, Param, RadioCmd};
use ferrite_core::sigint::{self, Hit, Point, Profile};

use ferrite_ui::fonts::{BODY, BODY_B, TITLE};
use ferrite_ui::gfx::*;
use ferrite_ui::panel::{Panel, H, W};
use ferrite_ui::text::Buf;
use ferrite_ui::widgets as w;
use ufmt::uwrite;

/// Activity scanner state. The log itself lives on the App so it survives leaving the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SigScan {
    /// Point now tuned, or the next one to tune.
    pub at: u16,
    /// 0 sweep, 1 hit, 2 log, 3 row, 4 tone, 5 profile, 6 bands, 7 busiest, 8 hours.
    pub page: u8,
    pub sel: u16,
    /// Frequency under the dwell, 0 when sweeping.
    pub hold: Freq10,
    pub since: u32,
    pub paused: bool,
    /// Strongest RSSI seen on this hit, dBm.
    pub rssi: i16,
    /// DTMF digits heard on this hit.
    pub dtmf: [u8; 8],
    pub dtmf_n: u8,
    pub profile: u8,
    /// Quiet steps since the last priority look.
    pub since_prio: u8,
    /// This step is a priority look, not a sweep step.
    pub prio: bool,
    /// This priority look is a Close Call sample.
    pub close_look: bool,
    /// Range segment the Radio task is scanning.
    pub seg: u16,
    /// Learned noise floor, dBm.
    pub floor: i16,
    /// The floor has at least one quiet sample.
    pub floor_seen: bool,
}

/// Open a scanner page, or refuse it in Low Power Mode when that page would sweep.
pub fn open_checked(app: &mut App, page: u8) -> Option<Screen> {
    if app.low_power() && matches!(page, 0 | 11 | 12 | 13 | 21) {
        app.lpm_refuse();
        return None;
    }
    Some(open_page(app, page))
}

/// Open the scanner on `page`. Safe boot refuses the scanner and shows why.
pub fn open_page(app: &mut App, page: u8) -> Screen {
    app.sigint_hold = None;
    app.sigint_tuned = false;
    // A scan already running on another slot keeps a chip from the activity scan's fast pass.
    for slot in 0..3u8 {
        if slot != app.active {
            app.out.push(RadioCmd::Scan { slot, on: false });
        }
    }
    let profile = app.sigint.profile;
    let page = if app.safe_boot { 16 } else { page };
    Screen::ScanSig(SigScan {
        at: 0,
        page,
        sel: 0,
        hold: 0,
        since: app.now,
        paused: false,
        rssi: -127,
        dtmf: [0; 8],
        dtmf_n: 0,
        profile,
        since_prio: 0,
        prio: false,
        close_look: false,
        seg: 0,
        floor: sigint::FLOOR_START,
        floor_seen: false,
    })
}

/// MENU 0 4 9 1, and the jump list.
pub fn open(app: &mut App) -> Screen {
    open_page(app, 0)
}

/// Put the slot back after the scanner. Safe to call when the scanner is not holding the slot.
pub fn leave(app: &mut App) {
    if !app.sigint_tuned && app.sigint_hold.is_none() {
        return;
    }
    app.sigint_tuned = false;
    let slot = app.active;
    app.out.push(RadioCmd::Scan { slot, on: false });
    app.out.push(RadioCmd::Counter(false));
    if let Some((slot, freq, mode)) = app.sigint_hold.take() {
        app.out.push(RadioCmd::TuneSlot { slot, freq });
        app.out.push(RadioCmd::SlotParam {
            slot,
            param: Param::Mode,
            value: mode as i32,
        });
        app.send_slot(slot);
    }
}

impl SigScan {
    fn profile(self) -> Profile {
        Profile::from_id(self.profile)
    }

}

impl View for SigScan {
    fn name(self) -> &'static str {
        "Scan"
    }

    fn title(self, _app: &App, b: &mut Buf<10>) {
        b.set(b"Scan");
    }

    fn key(self, app: &mut App, e: KeyEvent, store: &impl ChannelStore) {
        if !matches!(e.press, Press::Short | Press::Repeat) {
            return;
        }
        if self.page >= 24 || app.v5.dark {
            let s = super::lookout5::key(self, app, e.key, store);
            if s.page != self.page {
                app.forget(1, 1);
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
        let mut s = self;
        match e.key {
            Key::Exit if s.page == 16 => {
                leave(app);
                app.back();
                return;
            }
            Key::Exit if s.page == 23 => {
                s.page = if s.prio { 0 } else { 21 };
                s.hold = 0;
                s.prio = false;
                app.sigint_tuned = false;
            }
            Key::Exit if s.page >= 2 => s.page = 0,
            Key::Exit => {
                leave(app);
                app.back();
                return;
            }
            Key::Digit(1) if matches!(s.page, 0 | 1 | 4 | 6 | 7 | 8) => s.paused = !s.paused,
            Key::Digit(2) if s.page < 9 || s.page == 16 => {
                s.page = if s.page == 2 || s.page == 3 { 0 } else { 2 };
                s.sel = 0;
            }
            Key::Digit(3) if s.page == 2 || s.page == 7 => app.sigint.clear(),
            Key::Digit(3) if s.page == 9 => app.prefs.reset_scan(),
            Key::Digit(3) if s.page == 10 => app.prefs.ignore_clear(),
            Key::Digit(3) if s.page == 14 => app.prefs.birdie_clear(),
            Key::Digit(4) if s.page < 9 => {
                s.page = 5;
                s.sel = s.profile as u16;
            }
            Key::Digit(5) if matches!(s.page, 17..=20) => {
                s.page = match s.page {
                    17 => 18,
                    18 => 19,
                    19 => 20,
                    _ => 17,
                };
            }
            Key::Digit(5) if matches!(s.page, 0 | 6 | 7 | 8) => {
                s.page = match s.page {
                    6 => 7,
                    7 => 8,
                    8 => 0,
                    _ => 6,
                };
                s.sel = 0;
            }
            Key::Digit(6) if s.page == 3 => {
                if let Some(h) = app.sigint.get(s.sel as usize) {
                    if !app.prefs.ignore_add(h.freq, sigint::TAG_USER) {
                        app.show_toast(b"Ignore list", b"list is full", false);
                    }
                }
            }
            Key::Digit(6) if s.page == 17 => {
                app.prefs.gps_log = !app.prefs.gps_log;
                app.prefs.dirty = true;
            }
            Key::Digit(4) if s.page == 17 => {
                app.prefs.auto_pack = !app.prefs.auto_pack;
                app.prefs.dirty = true;
            }
            Key::Digit(6) if s.page == 0 => {
                s.page = 9;
                s.sel = 0;
            }
            Key::Digit(8) if s.page == 0 => {
                s.page = 24;
                s.sel = 0;
            }
            Key::Menu if s.page == 5 => {
                s.profile = s.sel.min(3) as u8;
                app.sigint.profile = s.profile;
                app.sigint.dirty = true;
                s.at = 0;
                s.page = 0;
                s.prio = false;
                app.sigint_tuned = false;
            }
            Key::Menu if s.page == 2 || s.page == 7 => {
                if let Some(h) = row_at(app, s) {
                    app.sigint.seen(h.freq);
                    if let Some(i) = (0..app.sigint.len())
                        .find(|&i| app.sigint.get(i).is_some_and(|r| r.freq == h.freq))
                    {
                        s.sel = i as u16;
                        s.page = 3;
                    }
                }
            }
            Key::Menu if s.page == 11 => {
                s.at = 0;
                s.since = app.now;
                s.rssi = 0;
                s.paused = true;
                s.sel = 0;
                app.prefs.self_bits = 0;
                app.prefs.probe = true;
                app.prefs.probe_rw = 0;
                app.prefs.probe_cycle = 0;
            }
            Key::Menu if s.page == 12 => {
                app.prefs.birdie_n = 0;
                app.prefs.birdie = [(0, 0); sigint::BIRDIE_CAP];
                s.page = 13;
                s.at = 0;
                s.sel = 0;
                s.since = app.now;
                s.prio = false;
                app.sigint_tuned = false;
            }
            Key::Menu if s.page == 14 => {
                if let Some(&(f, _)) = app.prefs.birdie.get(s.sel as usize).filter(|_| (s.sel as u8) < app.prefs.birdie_n) {
                    let _ = app.prefs.ignore_add(f, sigint::TAG_BIRDIE);
                }
            }
            Key::Menu if s.page == 15 => {
                app.prefs.pack = s.sel.min(6) as u8;
                app.prefs.dirty = true;
                s.page = 0;
            }
            Key::Menu if s.page == 17 && app.gps_ok => {
                let (pack, _, _) = ferrite_core::places::nearest_pack(app.gps_lat, app.gps_lon);
                app.prefs.pack = pack;
                app.prefs.dirty = true;
                app.show_toast(b"Label pack", ferrite_core::places::pack_name(pack).as_bytes(), false);
            }
            Key::Menu if s.page == 23 => {
                s.page = if s.prio { 0 } else { 21 };
                s.hold = 0;
                app.sigint_tuned = false;
            }
            Key::Left | Key::Right if s.page == 9 => adjust_setting(app, s.sel, e.key == Key::Right),
            Key::Left | Key::Right if s.page == 22 => adjust_close(app, s.sel, e.key == Key::Right),
            Key::Up | Key::Down if matches!(s.page, 2 | 5 | 7 | 9 | 10 | 14 | 15 | 22) => {
                let n = list_len(app, s.page);
                if n > 0 {
                    s.sel = if e.key == Key::Up {
                        s.sel.saturating_sub(1)
                    } else {
                        (s.sel + 1).min(n - 1)
                    };
                }
            }
            _ => {}
        }
        if s.page != self.page {
            app.forget(1, 1);
        }
        app.screen = Screen::ScanSig(s);
    }

    fn ptt(self, app: &mut App, down: bool) {
        if down {
            app.show_toast(b"Scanner", b"receive only", false);
        }
    }

    fn tick(self, app: &mut App, live: &LiveAll) {
        app.seen = app.now;
        if app.sigint.flash_refused {
            app.sigint.flash_refused = false;
            app.show_toast(b"Flash read only", b"RAM log kept", false);
        }
        if app.now.wrapping_sub(app.sigint_awake) >= 4000 {
            app.sigint_awake = app.now;
            app.out.push(RadioCmd::Activity);
        }
        if self.page == 11 {
            hold_sweep(app, live);
            selftest_tick(self, app, live);
            return;
        }
        if self.page == 13 {
            hold_sweep(app, live);
            birdie_tick(self, app, live);
            return;
        }
        if self.page == 21 || (self.page == 23 && self.hold != 0) {
            close_tick(self, app, live);
            return;
        }
        if self.page >= 24 {
            if self.page != 31 || !app.v5.night_on {
                hold_sweep(app, live);
            }
            super::lookout5::tick(self, app, live);
            return;
        }
        // Log, detail and profile pages hold the sweep. Band, busiest and hour views keep scanning.
        // The Radio task owns the sweep, so holding the page has to stop that scan.
        if matches!(self.page, 2 | 3 | 5 | 9 | 10 | 12 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 22 | 23) || self.paused {
            hold_sweep(app, live);
            return;
        }
        let batt = app.batt_pct();
        if batt != 255 && batt <= 10 {
            let mut s = self;
            s.paused = true;
            app.screen = Screen::ScanSig(s);
            app.show_toast(b"Low battery", b"scan paused", false);
            return;
        }
        let slot = app.active;
        let lv = live.slots[slot as usize];
        let mut s = self;
        if s.page == 1 || s.page == 4 {
            if lv.rssi_raw > s.rssi {
                s.rssi = lv.rssi_raw;
            }
            if lv.dtmf.len() as u8 > s.dtmf_n {
                s.dtmf_n = lv.dtmf.len().min(8) as u8;
                for i in 0..s.dtmf_n as usize {
                    s.dtmf[i] = lv.dtmf.char(i);
                }
            }
            let tone = match live.mode {
                ferrite_core::msg::ModeLive::Probe { tone, .. } if tone != 0 => tone,
                _ => 0,
            };
            let waited = app.now.wrapping_sub(s.since);
            if s.page == 1 && waited >= sigint::DWELL_MS {
                if ferrite_core::bandplan::am(s.hold) {
                    finish_hit(app, &mut s, 0);
                } else {
                    s.page = 4;
                    s.since = app.now;
                }
            } else if s.page == 4 && (tone != 0 || waited >= sigint::TONE_MS) {
                finish_hit(app, &mut s, tone);
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
        // The Radio task's range scan owns the sweep. Its fast pass is 15 ms and stops on the learned floor.
        let mut noise = sigint::Noise { floor: s.floor, seen: s.floor_seen };
        // SIDE1 opens the squelch with no carrier. That reading is not a quiet sample and not a hit.
        if !lv.carrier && !lv.held && !lv.squelch_open {
            noise.quiet(lv.rssi_raw);
            s.floor = noise.floor;
            s.floor_seen = noise.seen;
        }
        let margin = app.prefs.squelch;
        let radio_hit = lv.held && lv.scanning;
        // The harness can inject a carrier the scan engine has not held yet. Monitor alone is not a carrier.
        let test_hit = lv.scanning && lv.carrier && noise.over(lv.rssi_raw, margin);
        if (radio_hit || test_hit) && on_segment(s, lv.freq) && !app.prefs.ignored(lv.freq) {
            app.out.push(RadioCmd::Scan { slot, on: false });
            s.page = 1;
            s.hold = lv.freq;
            s.since = app.now;
            s.rssi = lv.rssi_raw;
            s.dtmf = [0; 8];
            s.dtmf_n = 0;
            app.sigint_tuned = false;
            app.screen = Screen::ScanSig(s);
            return;
        }
        if lv.scanning {
            s.since = app.now;
            app.screen = Screen::ScanSig(s);
            return;
        }
        // The range ended, or has not started. Hand the next segment to the scan engine.
        if app.sigint_tuned {
            s.seg = s.seg.wrapping_add(1);
            s.since_prio = s.since_prio.saturating_add(1);
        }
        if sigint::profile_segment(s.profile(), s.seg).is_none() {
            s.seg = 0;
        }
        let seg = if s.since_prio >= app.prefs.priority_every {
            s.since_prio = 0;
            s.prio = true;
            let list = sigint::priority(s.profile());
            let freq = list[s.seg as usize % list.len().max(1)];
            sigint::Segment { lo: freq, hi: freq, step: 1, am: ferrite_core::bandplan::am(freq) }
        } else {
            s.prio = false;
            let Some(seg) = sigint::profile_segment(s.profile(), s.seg) else { return };
            seg
        };
        let prefs = app.prefs;
        start_range(app, slot, seg, &prefs);
        s.since = app.now;
        app.sigint_tuned = true;
        app.screen = Screen::ScanSig(s);
    }

    fn render(self, app: &mut App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
        let lv = cx.live.slots[app.active as usize];
        let tone = match cx.live.mode {
            ferrite_core::msg::ModeLive::Probe { tone, .. } => tone,
            _ => 0,
        };
        app.sigint_dev = (cx.live.chips, cx.dev.selftest.si4732, cx.dev.battery_mv, cx.dev.battery_pct);
        app.page(lcd, self.page);
        if app.dirty(
            1,
            Mix::new()
                .h(&self.page)
                .h(&self.at)
                .h(&self.sel)
                .h(&self.paused)
                .h(&self.profile)
                .h(&self.prio)
                .h(&self.hold)
                .h(&self.rssi)
                .h(&self.dtmf_n)
                .h(&lv.freq)
                .h(&lv.rssi_raw)
                .h(&tone)
                .h(&app.sigint.len())
                .h(&app.prefs.pack)
                .h(&app.prefs.ignore_n)
                .h(&app.prefs.self_bits)
                .h(&app.prefs.birdie_n)
                .h(&app.prefs.dwell_ms)
                .h(&app.prefs.probe_rw)
                .h(&app.gps_ok)
                .h(&app.gps_sats)
                .h(&app.gps_nmea_n)
                .h(&app.gps_lat)
                .h(&app.prefs.cc_dbm)
                .h(&app.prefs.gps_log)
                .all(&app.sigint.hours)
                .get(),
        ) {
            match self.page {
                2 | 7 => draw_list(app, lcd, self, self.page == 7),
                3 => draw_row(app, lcd, self),
                5 => draw_profiles(lcd, self),
                6 => draw_bands(app, lcd, self),
                8 => draw_hours(app, lcd),
                9 => draw_settings(app, lcd, self),
                10 => draw_ignore(app, lcd, self),
                11 => draw_selftest(app, lcd, self),
                12 => draw_birdie_prompt(lcd),
                13 | 14 => draw_birdies(app, lcd, self),
                15 => draw_packs(lcd, self),
                16 => draw_safe(lcd),
                17 => draw_gps(app, lcd, cx),
                18 => draw_map(app, lcd),
                19 => draw_sats(lcd, cx),
                20 => draw_nmea(app, lcd),
                21 => draw_close(app, lcd, self, lv.freq, lv.rssi_raw),
                22 => draw_close_set(app, lcd, self),
                23 => draw_close_alert(app, lcd, self, lv.rssi_raw, tone),
                24..=33 => super::lookout5::draw(app, lcd, self, cx.live),
                _ => draw_scan(app, lcd, self, lv.freq, lv.rssi_raw, tone, &lv.dtmf),
            }
        }
    }

    fn hints(self, _: &App) -> Hints {
        match self.page {
            2 | 7 => hints!("2" "Scan", "3" "Clear", "OK" "Open"),
            5 | 15 => hints!("OK" "Use", "BACK" "Back"),
            3 => hints!("6" "Ignore", "2" "Log", "BACK" "Back"),
            6..=8 => hints!("5" "Next", "2" "Log", "BACK" "Back"),
            9 => hints!("3" "Reset", "BACK" "Back"),
            10 | 14 => hints!("3" "Clear", "OK" "Keep", "BACK" "Back"),
            11 | 12 => hints!("OK" "Start", "BACK" "Back"),
            13 => hints!("BACK" "Back"),
            16 => hints!("BACK" "Back"),
            17 => hints!("5" "Next", "6" "Log", "OK" "Pack"),
            18..=20 => hints!("5" "Next", "BACK" "Back"),
            21 => hints!("BACK" "Back"),
            22 => hints!("BACK" "Back"),
            23 => hints!("OK" "Scan", "BACK" "Back"),
            24..=33 => hints!("OK" "Go", "BACK" "Back"),
            _ if self.paused => hints!("1" "Run", "4" "Prof", "6" "Set"),
            _ => hints!("1" "Pause", "4" "Prof", "6" "Set"),
        }
    }
}

/// Stop the range scan while a page is not sweeping. The same segment starts again when the sweep resumes.
fn hold_sweep(app: &mut App, live: &LiveAll) {
    let slot = app.active;
    if live.slots[slot as usize].scanning {
        app.out.push(RadioCmd::Scan { slot, on: false });
        app.sigint_tuned = false;
    }
}

/// The radio is on the range the sweep last handed to the scan engine.
fn on_segment(s: SigScan, freq: Freq10) -> bool {
    if freq == 0 {
        return false;
    }
    if s.prio {
        let list = sigint::priority(s.profile());
        return list[s.seg as usize % list.len().max(1)] == freq;
    }
    sigint::profile_segment(s.profile(), s.seg).is_some_and(|seg| freq >= seg.lo && freq <= seg.hi)
}

fn row_at(app: &App, s: SigScan) -> Option<Hit> {
    if s.page == 7 {
        app.sigint.busiest(s.sel as usize)
    } else {
        app.sigint.get(s.sel as usize)
    }
}

/// Start one range on the Radio task's scan engine. The engine's fast pass walks it.
fn start_range(app: &mut App, slot: u8, seg: sigint::Segment, prefs: &sigint::Prefs) {
    use ferrite_core::msg::{RANGE_HI, RANGE_LO, RANGE_MARGIN, RANGE_SKIP, RANGE_STEP};
    if app.sigint_hold.is_none() {
        app.sigint_hold = Some((slot, app.slot(slot).freq(), app.slot(slot).cfg().mode));
    }
    app.out.push(RadioCmd::Activity);
    // The scan engine listens on the current frequency first. Tune to the range before it starts,
    // or a carrier on the old channel holds the sweep there.
    app.out.push(RadioCmd::TuneSlot { slot, freq: seg.lo });
    app.out.push(RadioCmd::SlotParam {
        slot,
        param: Param::Mode,
        value: if seg.am { 2 } else { 0 },
    });
    app.out.push(RadioCmd::ScanRangeSet { slot, what: RANGE_LO, f: seg.lo });
    app.out.push(RadioCmd::ScanRangeSet { slot, what: RANGE_HI, f: seg.hi });
    app.out.push(RadioCmd::ScanRangeSet { slot, what: RANGE_STEP, f: seg.step.max(1) });
    app.out.push(RadioCmd::ScanRangeSet { slot, what: RANGE_MARGIN, f: prefs.squelch.clamp(6, 20) as u32 });
    let mut skips = 0usize;
    for &(f, _) in prefs.ignore.iter().take(prefs.ignore_n as usize) {
        if f >= seg.lo && f <= seg.hi && skips < ferrite_core::msg::RANGE_SKIPS {
            app.out.push(RadioCmd::ScanRangeSet { slot, what: RANGE_SKIP, f });
            skips += 1;
        }
    }
    app.out.push(RadioCmd::ScanResume { slot, code: 1 });
    app.out.push(RadioCmd::Scan { slot, on: true });
}

fn tune(app: &mut App, slot: u8, p: Point) {
    if app.sigint_hold.is_none() {
        app.sigint_hold = Some((slot, app.slot(slot).freq(), app.slot(slot).cfg().mode));
    }
    app.out.push(RadioCmd::TuneSlot { slot, freq: p.freq });
    app.out.push(RadioCmd::SlotParam {
        slot,
        param: Param::Mode,
        value: if p.am { 2 } else { 0 },
    });
    app.sigint_tuned = true;
}

fn finish_hit(app: &mut App, s: &mut SigScan, tone: u16) {
    log_hit(app, s.hold, s.rssi, tone, &s.dtmf, s.dtmf_n);
    s.page = 0;
    s.hold = 0;
    if !s.prio {
        s.at = s.at.wrapping_add(1);
        s.seg = s.seg.wrapping_add(1);
    }
    s.prio = false;
    s.since = app.now;
    s.dtmf_n = 0;
    app.sigint_tuned = false;
}

fn log_hit(app: &mut App, freq: Freq10, rssi: i16, tone: u16, dtmf: &[u8; 8], dtmf_n: u8) {
    log_hit_ex(app, freq, rssi, tone, dtmf, dtmf_n, false);
}

fn log_hit_ex(app: &mut App, freq: Freq10, rssi: i16, tone: u16, dtmf: &[u8; 8], dtmf_n: u8, close: bool) {
    if freq == 0 || app.prefs.ignored(freq) || app.safe_boot {
        return;
    }
    let clock = app.radio.minute.0.unwrap_or(0xFFFF);
    let mut hit = Hit::heard(freq, app.now / 1000, clock, rssi, tone, *dtmf, dtmf_n);
    hit.close = close;
    if app.prefs.gps_log && app.gps_ok {
        hit.gps = true;
        hit.lat = app.gps_lat;
        hit.lon = app.gps_lon;
    }
    if app.sigint.note(hit) && !(close && app.prefs.cc_dnd) {
        app.seen = app.now;
        app.out.push(RadioCmd::Chime {
            sound: app.aprs.sound.max(1),
            level: app.set.msg_level(),
        });
        let mut body = Buf::<22>::new();
        body.push(w::freq3(freq).as_bytes());
        app.show_toast(if close { b"CLOSE CALL" } else { b"NEW" }, body.as_bytes(), true);
    }
}

fn close_alert(app: &mut App, freq: Freq10, rssi: i16, tone: u16) {
    log_hit_ex(app, freq, rssi, tone, &[0; 8], 0, true);
}

fn draw_scan(
    app: &App,
    lcd: &mut impl Panel,
    s: SigScan,
    freq: Freq10,
    rssi: i16,
    tone: u16,
    dtmf: &ferrite_core::dtmfrx::Heard,
) {
    let f = if s.hold != 0 { s.hold } else { freq };
    let head: &[u8] = if s.paused {
        b"Paused"
    } else if s.page == 4 {
        b"Tone"
    } else if s.page == 1 {
        b"Hit"
    } else if s.prio {
        b"Priority"
    } else {
        b"Sweeping"
    };
    w::field(
        lcd,
        8,
        108,
        26,
        44,
        40,
        head,
        const { &w::st(&BODY_B, TEXT, BG, Align::Left) },
    );
    w::field(
        lcd,
        120,
        W - 128,
        26,
        44,
        40,
        s.profile().name().as_bytes(),
        const { &w::st(&BODY, SUB, BG, Align::Right) },
    );
    w::field(
        lcd,
        8,
        W - 16,
        48,
        80,
        74,
        w::freq3(f).as_bytes(),
        const { &w::st(&TITLE, TEXT, BG, Align::Left) },
    );
    w::field(
        lcd,
        8,
        W - 16,
        84,
        104,
        100,
        ferrite_core::places::shown(app.prefs.pack, f).as_bytes(),
        const { &w::st(&BODY_B, AMBER, BG, Align::Left) },
    );
    let mut line = Buf::<28>::new();
    let _ = uwrite!(line, "{} dBm", rssi);
    w::field(
        lcd,
        8,
        W - 16,
        108,
        128,
        124,
        line.as_bytes(),
        const { &w::st(&BODY, TEXT, BG, Align::Left) },
    );
    let mut tone_b = Buf::<16>::new();
    let shown_tone = if s.page == 4 { tone } else { 0 };
    crate::slot::tone_text(shown_tone, &mut tone_b);
    if tone_b.is_empty() {
        tone_b.set(if s.page == 4 {
            b"searching"
        } else {
            b"listening"
        });
    }
    w::field(
        lcd,
        8,
        W - 16,
        132,
        152,
        148,
        tone_b.as_bytes(),
        const { &w::st(&BODY, TEXT, BG, Align::Left) },
    );
    let mut d = Buf::<16>::new();
    if dtmf.is_empty() {
        d.set(b"no DTMF");
    } else {
        d.set(b"DTMF ");
        for i in 0..dtmf.len().min(8) {
            d.push(&[dtmf.char(i)]);
        }
    }
    w::field(
        lcd,
        8,
        W - 16,
        156,
        176,
        172,
        d.as_bytes(),
        const { &w::st(&BODY, TEXT, BG, Align::Left) },
    );
    let mut foot = Buf::<28>::new();
    if app.prefs.birdie_at(f) {
        foot.set(b"birdie");
    } else if app.prefs.ignored(f) {
        foot.set(b"ignored");
    } else {
        let _ = uwrite!(foot, "{} logged", app.sigint.len());
    }
    w::field(
        lcd,
        8,
        W - 16,
        184,
        204,
        200,
        foot.as_bytes(),
        const { &w::st(&BODY, SUB, BG, Align::Left) },
    );
    let mut est = Buf::<28>::new();
    let left = sigint::profile_len(s.profile()).saturating_sub(s.at);
    let secs = left as u32 * sigint::STEP_MS / 1000;
    let batt = app.batt_pct();
    if batt == 255 {
        let _ = uwrite!(est, "pass {}s", secs);
    } else {
        let _ = uwrite!(est, "pass {}s  bat {}%", secs, batt);
    }
    w::field(
        lcd,
        8,
        W - 16,
        208,
        228,
        224,
        est.as_bytes(),
        const { &w::st(&BODY, SUB, BG, Align::Left) },
    );
}

fn draw_list(app: &App, lcd: &mut impl Panel, s: SigScan, busy: bool) {
    w::field(
        lcd,
        8,
        W - 16,
        24,
        42,
        38,
        if busy { b"Busiest" } else { b"Hit log" },
        const { &w::st(&BODY_B, TEXT, BG, Align::Left) },
    );
    if app.sigint.is_empty() {
        w::field(
            lcd,
            8,
            W - 16,
            60,
            80,
            76,
            b"No hits yet",
            const { &w::st(&BODY, SUB, BG, Align::Left) },
        );
        return;
    }
    let rows = 8usize;
    let start = (s.sel as usize).saturating_sub(rows - 1);
    for row in 0..rows {
        let i = start + row;
        let h = if busy {
            app.sigint.busiest(i)
        } else {
            app.sigint.get(i)
        };
        let y = 46 + row as i32 * 28;
        let Some(h) = h else {
            w::field(lcd, 8, W - 16, y, y + 18, y + 14, b"", const { &w::st(&BODY, TEXT, BG, Align::Left) });
            continue;
        };
        let mut line = Buf::<28>::new();
        line.push(w::freq3(h.freq).as_bytes());
        let _ = uwrite!(line, " x{}", h.count);
        let color = if i == s.sel as usize {
            BLUE
        } else if h.fresh {
            AMBER
        } else {
            TEXT
        };
        let st = w::st(&BODY, color, BG, Align::Left);
        w::field(lcd, 8, 156, y, y + 18, y + 14, line.as_bytes(), &st);
        w::field(
            lcd,
            168,
            64,
            y,
            y + 18,
            y + 14,
            if h.fresh { b"NEW" } else { b"" },
            const { &w::st(&BODY_B, AMBER, BG, Align::Right) },
        );
    }
}

fn draw_row(app: &App, lcd: &mut impl Panel, s: SigScan) {
    let Some(h) = app.sigint.get(s.sel as usize) else {
        return;
    };
    w::field(
        lcd,
        8,
        W - 16,
        24,
        52,
        46,
        w::freq3(h.freq).as_bytes(),
        const { &w::st(&TITLE, TEXT, BG, Align::Left) },
    );
    w::field(
        lcd,
        8,
        W - 16,
        54,
        74,
        70,
        ferrite_core::places::shown(app.prefs.pack, h.freq).as_bytes(),
        const { &w::st(&BODY_B, AMBER, BG, Align::Left) },
    );
    let mut line = Buf::<32>::new();
    let _ = uwrite!(line, "x{}  peak {} dBm", h.count, h.rssi);
    w::field(
        lcd,
        8,
        W - 16,
        76,
        96,
        92,
        line.as_bytes(),
        const { &w::st(&BODY, TEXT, BG, Align::Left) },
    );
    let mut tone_b = Buf::<16>::new();
    crate::slot::tone_text(h.tone, &mut tone_b);
    if tone_b.is_empty() {
        tone_b.set(b"no tone");
    }
    w::field(
        lcd,
        8,
        W - 16,
        98,
        118,
        114,
        tone_b.as_bytes(),
        const { &w::st(&BODY, TEXT, BG, Align::Left) },
    );
    let mut when = Buf::<32>::new();
    if h.last_clock != 0xFFFF {
        let _ = uwrite!(
            when,
            "{}:{}-{}:{}",
            ferrite_ui::text::Zero((h.first_clock / 60) as u32, 2),
            ferrite_ui::text::Zero((h.first_clock % 60) as u32, 2),
            ferrite_ui::text::Zero((h.last_clock / 60) as u32, 2),
            ferrite_ui::text::Zero((h.last_clock % 60) as u32, 2)
        );
    } else {
        let _ = uwrite!(when, "+{} s to +{} s", h.first_s, h.last_s);
    }
    w::field(
        lcd,
        8,
        W - 16,
        120,
        140,
        136,
        when.as_bytes(),
        const { &w::st(&BODY, TEXT, BG, Align::Left) },
    );
    if h.dtmf_n > 0 {
        w::field(
            lcd,
            8,
            W - 16,
            142,
            162,
            158,
            &h.dtmf[..h.dtmf_n as usize],
            const { &w::st(&BODY, TEXT, BG, Align::Left) },
        );
    }
    // Sparkline: one bar per saved RSSI sample.
    let base = 210;
    lcd.fill(12, base - 40, 214, 40, BG);
    for (i, sample) in h.spark.iter().enumerate() {
        if *sample == -128 {
            continue;
        }
        let mag = (-*sample as i32).clamp(0, 120);
        let bh = 4 + (120 - mag) * 36 / 120;
        let x = 16 + i as i32 * 26;
        lcd.fill(x, base - bh, 16, bh, BLUE);
    }
    lcd.fill(12, base, 210, 1, LINE);
}

fn draw_profiles(lcd: &mut impl Panel, s: SigScan) {
    w::field(
        lcd,
        8,
        W - 16,
        24,
        44,
        40,
        b"Profile",
        const { &w::st(&BODY_B, TEXT, BG, Align::Left) },
    );
    for (i, p) in Profile::ALL.iter().enumerate() {
        let y = 56 + i as i32 * 40;
        let color = if i as u16 == s.sel { BLUE } else { TEXT };
        let st = w::st(&BODY_B, color, BG, Align::Left);
        w::field(lcd, 8, 120, y, y + 22, y + 18, p.name().as_bytes(), &st);
        let n = sigint::profile_len(*p);
        let mut line = Buf::<20>::new();
        let _ = uwrite!(line, "{}", n);
        w::field(
            lcd,
            140,
            90,
            y,
            y + 22,
            y + 18,
            line.as_bytes(),
            const { &w::st(&BODY, SUB, BG, Align::Right) },
        );
    }
}

fn draw_bands(app: &App, lcd: &mut impl Panel, s: SigScan) {
    w::field(
        lcd,
        8,
        W - 16,
        24,
        42,
        38,
        b"Band activity",
        const { &w::st(&BODY_B, TEXT, BG, Align::Left) },
    );
    let bands = s.profile().bands();
    let mut peak = 1u16;
    for b in bands {
        peak = peak.max(app.sigint.band_hits(*b));
    }
    let rows = bands.len();
    let step = if rows > 8 { 20 } else { 28 };
    for (i, b) in bands.iter().enumerate() {
        let y = 46 + i as i32 * step;
        w::field(
            lcd,
            8,
            70,
            y,
            y + 18,
            y + 14,
            b.name().as_bytes(),
            const { &w::st(&BODY, TEXT, BG, Align::Left) },
        );
        let n = app.sigint.band_hits(*b);
        let width = 8 + (n as i32 * 120 / peak as i32);
        lcd.fill(78, y + 4, 128, 12, BG);
        let birdie = app.prefs.ignore[..app.prefs.ignore_n as usize]
            .iter()
            .any(|&(freq, tag)| tag == sigint::TAG_BIRDIE && sigint::band_of(freq) == *b);
        lcd.fill(78, y + 4, width, 12, if birdie { AMBER } else if n == 0 { LINE } else { BLUE });
        let mut line = Buf::<8>::new();
        let _ = uwrite!(line, "{}", n);
        w::field(
            lcd,
            204,
            28,
            y,
            y + 18,
            y + 14,
            line.as_bytes(),
            const { &w::st(&BODY, SUB, BG, Align::Right) },
        );
    }
}

fn draw_hours(app: &App, lcd: &mut impl Panel) {
    w::field(
        lcd,
        8,
        W - 16,
        24,
        42,
        38,
        b"By hour",
        const { &w::st(&BODY_B, TEXT, BG, Align::Left) },
    );
    let peak = app.sigint.hours.iter().copied().max().unwrap_or(0).max(1);
    let base = 200;
    for (h, &n) in app.sigint.hours.iter().enumerate() {
        let bh = if n == 0 {
            2
        } else {
            4 + n as i32 * 120 / peak as i32
        };
        let x = 10 + h as i32 * 9;
        lcd.fill(x, base - 124, 7, 124, BG);
        lcd.fill(x, base - bh, 7, bh, if n == 0 { LINE } else { BLUE });
    }
    lcd.fill(8, base, 220, 1, LINE);
    w::field(
        lcd,
        8,
        40,
        206,
        224,
        220,
        b"0",
        const { &w::st(&BODY, SUB, BG, Align::Left) },
    );
    w::field(
        lcd,
        100,
        40,
        206,
        224,
        220,
        b"12",
        const { &w::st(&BODY, SUB, BG, Align::Left) },
    );
    w::field(
        lcd,
        190,
        40,
        206,
        224,
        220,
        b"23",
        const { &w::st(&BODY, SUB, BG, Align::Left) },
    );
}

fn list_len(app: &App, page: u8) -> u16 {
    match page {
        5 => 4,
        9 => 3,
        10 => app.prefs.ignore_n as u16,
        14 => app.prefs.birdie_n as u16,
        15 => 7,
        22 => 7,
        _ => app.sigint.len() as u16,
    }
}

fn adjust_setting(app: &mut App, sel: u16, up: bool) {
    match sel {
        0 => return, // The sweep uses the Radio task's 15 ms fast pass.
        1 => {
            let s = app.prefs.squelch;
            app.prefs.squelch = if up { (s + 1).min(20) } else { (s - 1).max(6) };
        }
        _ => {
            let p = app.prefs.priority_every;
            app.prefs.priority_every = if up { (p + 1).min(32) } else { p.saturating_sub(1).max(4) };
        }
    }
    app.prefs.dirty = true;
}

fn selftest_tick(mut s: SigScan, app: &mut App, live: &LiveAll) {
    const BANDS: [Freq10; 6] = [
        ferrite_core::freq::mhz(146) + 52_000,
        ferrite_core::freq::mhz(446),
        ferrite_core::freq::mhz(162) + 40_000,
        ferrite_core::freq::mhz(121) + 50_000,
        ferrite_core::freq::mhz(156) + 80_000,
        ferrite_core::lookout5::LORA_FREQ,
    ];
    if !s.paused {
        return;
    }
    let slot = app.active;
    let lv = live.slots[slot as usize];
    if s.at < 6 {
        let f = BANDS[s.at as usize];
        if !app.sigint_tuned || app.now.wrapping_sub(s.since) >= 250 {
            if app.sigint_tuned && lv.freq == f {
                if (-140..=-20).contains(&lv.rssi_raw) {
                    s.rssi = s.rssi.saturating_add(1);
                }
                s.at += 1;
                app.sigint_tuned = false;
            } else {
                tune(app, slot, Point { freq: f, am: ferrite_core::bandplan::am(f) });
                s.since = app.now;
            }
        }
        app.screen = Screen::ScanSig(s);
        return;
    }
    if app.prefs.probe_rw == 0 {
        app.screen = Screen::ScanSig(s);
        return;
    }
    // GPS: pass when the module has sent a sentence, a satellite, or a fix. Wait up to 8 s.
    if s.sel == 0 {
        s.sel = 1;
        s.since = app.now;
    }
    let gps_ok = app.gps_nmea_n > 0 || app.gps_sats > 0 || app.gps_ok;
    if !gps_ok && app.now.wrapping_sub(s.since) < 8_000 {
        app.screen = Screen::ScanSig(s);
        return;
    }
    let (chips, si, mv, _) = app.sigint_dev;
    let mut bits = 0u8;
    if chips & 1 != 0 {
        bits |= 1;
    }
    if chips & 2 != 0 {
        bits |= 2;
    }
    if si {
        bits |= 4;
    }
    if s.rssi >= 6 {
        bits |= 8;
    }
    if app.prefs.probe_rw == 1 {
        bits |= 16;
    }
    if app.prefs.probe_cycle == 1 {
        bits |= 32;
    }
    if (6000..=9000).contains(&mv) {
        bits |= 64;
    }
    if gps_ok {
        bits |= 128;
    }
    app.prefs.self_bits = bits;
    app.prefs.self_mv = mv;
    app.prefs.dirty = true;
    s.rssi = -1;
    s.paused = false;
    app.prefs.probe = false;
    leave(app);
    app.screen = Screen::ScanSig(s);
}

fn birdie_tick(mut s: SigScan, app: &mut App, live: &LiveAll) {
    let slot = app.active;
    let lv = live.slots[slot as usize];
    if app.sigint_tuned && app.now.wrapping_sub(s.since) < 120 {
        return;
    }
    if app.sigint_tuned {
        if let Some(p) = sigint::birdie_point(s.at) {
            if lv.freq == p.freq && lv.rssi_raw >= -95 {
                if s.sel == 0 {
                    app.prefs.birdie_note(p.freq, lv.rssi_raw);
                } else if let Some(slotb) = app.prefs.birdie[..app.prefs.birdie_n as usize]
                    .iter_mut()
                    .find(|(hz, _)| hz.abs_diff(p.freq) <= 500)
                {
                    if lv.rssi_raw.abs_diff(slotb.1) > 8 {
                        slotb.1 = -200;
                    } else {
                        slotb.1 = lv.rssi_raw.saturating_sub(1000);
                    }
                }
            }
        }
        s.at = s.at.wrapping_add(1);
    }
    if sigint::birdie_point(s.at).is_none() {
        if s.sel == 0 {
            s.sel = 1;
            s.at = 0;
            s.hold = 1;
            app.sigint_tuned = false;
        } else {
            // Drop candidates that did not stay steady on the second pass.
            let mut kept = [(0, 0); sigint::BIRDIE_CAP];
            let mut n = 0u8;
            for &(freq, rssi) in &app.prefs.birdie[..app.prefs.birdie_n as usize] {
                if rssi < -500 {
                    kept[n as usize] = (freq, rssi + 1000);
                    n += 1;
                }
            }
            app.prefs.birdie = kept;
            app.prefs.birdie_n = n;
            s.page = 14;
            s.sel = 0;
            leave(app);
            app.screen = Screen::ScanSig(s);
            return;
        }
    }
    let Some(p) = sigint::birdie_point(s.at) else { return };
    tune(app, slot, p);
    s.since = app.now;
    app.screen = Screen::ScanSig(s);
}

fn draw_settings(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Scan settings");
    let rows = [
        (b"Fast pass".as_slice(), sigint::STEP_MS as i32, b"ms".as_slice()),
        (b"Margin".as_slice(), app.prefs.squelch as i32, b"dB".as_slice()),
        (b"Priority".as_slice(), app.prefs.priority_every as i32, b"ranges".as_slice()),
    ];
    for (i, (name, val, unit)) in rows.iter().enumerate() {
        let y = 52 + i as i32 * 28;
        let color = if i == s.sel as usize { BLUE } else { TEXT };
        w::field(lcd, 8, 120, y, y + 20, y + 16, name, &w::st(&BODY, color, BG, Align::Left));
        let mut line = Buf::<16>::new();
        let _ = uwrite!(line, "{} ", val);
        line.push(unit);
        w::field(lcd, 120, 110, y, y + 20, y + 16, line.as_bytes(), &w::st(&BODY, color, BG, Align::Right));
    }
    w::field(lcd, 8, W - 16, 150, 170, 166, b"Left/Right changes", const { &w::st(&BODY, SUB, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 174, 194, 190, b"3 resets defaults", const { &w::st(&BODY, SUB, BG, Align::Left) });
}

fn draw_ignore(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Ignore list");
    if app.prefs.ignore_n == 0 {
        w::field(lcd, 8, W - 16, 60, 80, 76, b"Nothing ignored", const { &w::st(&BODY, SUB, BG, Align::Left) });
        return;
    }
    for row in 0..7u16 {
        let i = row as usize;
        let y = 48 + row as i32 * 24;
        if i >= app.prefs.ignore_n as usize {
            break;
        }
        let (f, tag) = app.prefs.ignore[i];
        let mut line = Buf::<24>::new();
        line.push(w::freq3(f).as_bytes());
        line.push(if tag == sigint::TAG_BIRDIE { b" birdie" } else { b" ignore" });
        let color = if row == s.sel { BLUE } else { TEXT };
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, line.as_bytes(), &w::st(&BODY, color, BG, Align::Left));
    }
}

fn draw_selftest(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Self-test");
    let names: [&[u8]; 8] = [b"BK4829 A", b"BK4829 B", b"SI4732", b"RSSI bands", b"Log sector", b"Power cycle", b"Battery", b"GPS"];
    for (i, name) in names.iter().enumerate() {
        let y = 46 + i as i32 * 20;
        let bit = 1u8 << i;
        let mark: &[u8] = if s.rssi == 0 && app.prefs.self_bits == 0 {
            b"-"
        } else if app.prefs.self_bits & bit != 0 {
            b"PASS"
        } else if i == 5 && app.prefs.probe_cycle == 2 {
            b"WAIT"
        } else if s.at >= 5 && app.prefs.probe_rw != 0 {
            b"FAIL"
        } else {
            b"..."
        };
        w::field(lcd, 8, 140, y, y + 18, y + 14, name, const { &w::st(&BODY, TEXT, BG, Align::Left) });
        w::field(lcd, 150, 80, y, y + 18, y + 14, mark, const { &w::st(&BODY_B, TEXT, BG, Align::Right) });
    }
    let mut line = Buf::<20>::new();
    let _ = uwrite!(line, "{} mV", app.prefs.self_mv);
    w::field(lcd, 8, W - 16, 210, 228, 224, line.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
}

fn draw_birdie_prompt(lcd: &mut impl Panel) {
    title(lcd, b"Birdie search");
    w::field(lcd, 8, W - 16, 56, 76, 72, b"Disconnect the antenna", const { &w::st(&BODY, TEXT, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 80, 100, 96, b"or fit a dummy load.", const { &w::st(&BODY, TEXT, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 112, 132, 128, b"OK starts two sweeps.", const { &w::st(&BODY, SUB, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 140, 160, 156, b"Steady signals are listed.", const { &w::st(&BODY, SUB, BG, Align::Left) });
}

fn draw_birdies(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, if s.page == 13 { b"Searching" } else { b"Birdies" });
    if s.page == 13 {
        let mut line = Buf::<20>::new();
        let _ = uwrite!(line, "pass {}  {}", s.sel + 1, s.at);
        w::field(lcd, 8, W - 16, 56, 76, 72, line.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
        return;
    }
    if app.prefs.birdie_n == 0 {
        w::field(lcd, 8, W - 16, 60, 80, 76, b"No steady signals", const { &w::st(&BODY, SUB, BG, Align::Left) });
        return;
    }
    for row in 0..7u16 {
        let i = row as usize;
        if i >= app.prefs.birdie_n as usize {
            break;
        }
        let (f, rssi) = app.prefs.birdie[i];
        let y = 48 + row as i32 * 24;
        let mut line = Buf::<24>::new();
        line.push(w::freq3(f).as_bytes());
        let _ = uwrite!(line, " {}", rssi);
        let color = if row == s.sel { BLUE } else { TEXT };
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, line.as_bytes(), &w::st(&BODY, color, BG, Align::Left));
    }
}

fn draw_packs(lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Label packs");
    for i in 0..7u8 {
        let y = 48 + i as i32 * 24;
        let color = if i as u16 == s.sel { BLUE } else { TEXT };
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, ferrite_core::places::pack_name(i).as_bytes(), &w::st(&BODY, color, BG, Align::Left));
    }
}

fn draw_safe(lcd: &mut impl Panel) {
    title(lcd, b"Safe boot");
    w::field(lcd, 8, W - 16, 60, 80, 76, b"Scanner is off.", const { &w::st(&BODY, TEXT, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 88, 108, 104, b"Log writes are off.", const { &w::st(&BODY, TEXT, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 120, 140, 136, b"Power on without EXIT", const { &w::st(&BODY, SUB, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 144, 164, 160, b"to use them again.", const { &w::st(&BODY, SUB, BG, Align::Left) });
}

fn title(lcd: &mut impl Panel, text: &[u8]) {
    w::field(lcd, 8, W - 16, 24, 44, 40, text, const { &w::st(&BODY_B, TEXT, BG, Align::Left) });
}

fn line(lcd: &mut impl Panel, y: i32, text: &[u8]) {
    w::field(lcd, 8, W - 16, y, y + 18, y + 14, text, const { &w::st(&BODY, TEXT, BG, Align::Left) });
}

fn deg_text(v: i32, out: &mut Buf<16>) {
    let neg = v < 0;
    let a = v.unsigned_abs();
    let whole = a / 10_000_000;
    let frac = (a % 10_000_000) / 100;
    if neg {
        let _ = uwrite!(out, "-{}.{}", whole, ferrite_ui::text::Zero(frac, 5));
    } else {
        let _ = uwrite!(out, "{}.{}", whole, ferrite_ui::text::Zero(frac, 5));
    }
}

fn draw_gps(app: &App, lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
    title(lcd, b"GPS");
    let data = cx.store.data();
    let fix = data.fix().filter(|f| f.age_s != crate::gpsdata::FIXED_AGE && !f.phone);
    let state: &[u8] = match fix {
        Some(f) if f.three_d => b"3D fix",
        Some(_) => b"2D fix",
        None if app.gps_nmea_n > 0 || app.gps_sats > 0 => b"Searching",
        None => b"No fix",
    };
    line(lcd, 48, state);
    let mut sats = Buf::<28>::new();
    let _ = uwrite!(sats, "Sats {} used {}", app.gps_sats, fix.map(|f| f.used).unwrap_or(app.gps_used));
    line(lcd, 68, sats.as_bytes());
    if let Some(f) = fix {
        let mut hdop = Buf::<20>::new();
        let _ = uwrite!(hdop, "HDOP {}.{}", f.hdop_x10 / 10, f.hdop_x10 % 10);
        line(lcd, 88, hdop.as_bytes());
        let mut lat = Buf::<16>::new();
        let mut lon = Buf::<16>::new();
        deg_text(f.pos.lat, &mut lat);
        deg_text(f.pos.lon, &mut lon);
        let mut pos = Buf::<36>::new();
        pos.push(lat.as_bytes());
        pos.push(b"  ");
        pos.push(lon.as_bytes());
        line(lcd, 108, pos.as_bytes());
        let mut mot = Buf::<32>::new();
        let _ = uwrite!(mot, "Alt {} m  {} km/h  {}", f.alt_m, f.speed_kmh, f.heading);
        line(lcd, 128, mot.as_bytes());
        let mut utc = Buf::<20>::new();
        let _ = uwrite!(
            utc,
            "UTC {}:{}:{}",
            ferrite_ui::text::Zero(f.utc_s / 3600, 2),
            ferrite_ui::text::Zero((f.utc_s / 60) % 60, 2),
            ferrite_ui::text::Zero(f.utc_s % 60, 2)
        );
        line(lcd, 148, utc.as_bytes());
        let (pack, metres, brg) = ferrite_core::places::nearest_pack(f.pos.lat, f.pos.lon);
        let mut near = Buf::<36>::new();
        if metres >= 1000 {
            let _ = uwrite!(near, "{} km {} deg", metres / 1000, brg);
        } else {
            let _ = uwrite!(near, "{} m {} deg", metres, brg);
        }
        line(lcd, 168, ferrite_core::places::pack_name(pack).as_bytes());
        line(lcd, 188, near.as_bytes());
    } else {
        line(lcd, 88, b"Waiting for the ATGM336H");
    }
    let mut ttff = Buf::<24>::new();
    if app.gps_ttff_s != 0 {
        let _ = uwrite!(ttff, "TTFF {} s", app.gps_ttff_s);
    } else if app.gps_search_ms != 0 {
        let _ = uwrite!(ttff, "Search {} s", app.now.wrapping_sub(app.gps_search_ms) / 1000);
    } else {
        ttff.set(b"TTFF --");
    }
    line(lcd, 208, ttff.as_bytes());
    let mut log = Buf::<28>::new();
    let _ = uwrite!(
        log,
        "{}  auto pack {}",
        if app.prefs.gps_log { "Hits log GPS" } else { "Hits omit GPS" },
        if app.prefs.auto_pack { "on" } else { "off" }
    );
    line(lcd, 228, log.as_bytes());
}

fn draw_sats(lcd: &mut impl Panel, cx: &Cx<impl ChannelStore>) {
    title(lcd, b"Satellites");
    let data = cx.store.data();
    let n = data.sats().min(8);
    if n == 0 {
        line(lcd, 56, b"No satellites yet");
        return;
    }
    for i in 0..n {
        let Some(s) = data.sat(i) else { break };
        let y = 50 + i as i32 * 28;
        let mut name = Buf::<16>::new();
        let _ = uwrite!(name, "{}{} {}", if s.beidou { "B" } else { "G" }, s.prn, s.snr);
        w::field(lcd, 8, 70, y, y + 16, y + 13, name.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
        let width = (s.snr as i32).clamp(0, 50) * 3;
        lcd.fill(84, y + 2, 150, 12, BG);
        lcd.fill(84, y + 2, width, 12, if s.used { BLUE } else { LINE });
    }
}

fn draw_nmea(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"NMEA");
    if app.gps_nmea_n == 0 {
        line(lcd, 56, b"No sentences yet");
        return;
    }
    let mut count = Buf::<20>::new();
    let _ = uwrite!(count, "{} sentences", app.gps_nmea_n);
    line(lcd, 48, count.as_bytes());
    for row in 0..4u8 {
        let idx = app.nmea_i.wrapping_sub(1).wrapping_sub(row) as usize % 4;
        let n = app.nmea_len[idx] as usize;
        if n == 0 {
            continue;
        }
        let y = 72 + row as i32 * 36;
        let text = &app.nmea[idx][..n];
        let cut = text.len().min(28);
        w::field(lcd, 8, W - 16, y, y + 16, y + 13, &text[..cut], const { &w::st(&BODY, TEXT, BG, Align::Left) });
        if text.len() > cut {
            let rest = text.len().min(cut + 28);
            w::field(lcd, 8, W - 16, y + 16, y + 32, y + 29, &text[cut..rest], const { &w::st(&BODY, SUB, BG, Align::Left) });
        }
    }
}

fn draw_map(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"Map");
    let top = 48;
    let bot = 250;
    lcd.fill(8, top, W - 16, bot - top, BG);
    // North-up grid.
    for i in 0..5 {
        let x = 8 + i * ((W - 16) / 4);
        lcd.fill(x, top, 1, bot - top, LINE);
        let y = top + i * ((bot - top) / 4);
        lcd.fill(8, y, W - 16, 1, LINE);
    }
    w::field(lcd, W - 28, 24, 40, 40, 36, b"N", const { &w::st(&BODY_B, TEXT, BG, Align::Right) });
    if !app.gps_ok {
        line(lcd, 140, b"No fix");
        return;
    }
    let mut span = 20_000i32; // 0.002 deg, about 200 m, minimum
    let consider = |lat: i32, lon: i32, span: &mut i32| {
        *span = (*span).max((lat - app.gps_lat).abs()).max((lon - app.gps_lon).abs());
    };
    let shown = app.trail_n.min(8);
    for i in 0..shown {
        let (lat, lon) = app.trail[i as usize];
        consider(lat, lon, &mut span);
    }
    let (pack, metres, _) = ferrite_core::places::nearest_pack(app.gps_lat, app.gps_lon);
    if metres < 40_000 {
        for &(olat, olon) in ferrite_core::places::outline(pack) {
            consider(olat as i32 * 100_000, olon as i32 * 100_000, &mut span);
        }
    }
    span = span.saturating_mul(12) / 10;
    let map_w = W - 24;
    let map_h = bot - top - 8;
    let plot = |lat: i32, lon: i32| -> (i32, i32) {
        let x = 12 + map_w / 2 + ((lon - app.gps_lon) as i64 * (map_w / 2) as i64 / span as i64) as i32;
        let y = top + 4 + map_h / 2 - ((lat - app.gps_lat) as i64 * (map_h / 2) as i64 / span as i64) as i32;
        (x, y)
    };
    if metres < 40_000 {
        let pts = ferrite_core::places::outline(pack);
        for wdw in pts.windows(2) {
            let (x0, y0) = plot(wdw[0].0 as i32 * 100_000, wdw[0].1 as i32 * 100_000);
            let (x1, y1) = plot(wdw[1].0 as i32 * 100_000, wdw[1].1 as i32 * 100_000);
            stroke(lcd, x0, y0, x1, y1, SUB);
        }
    }
    for i in 0..shown {
        let (lat, lon) = app.trail[i as usize];
        let (x, y) = plot(lat, lon);
        lcd.fill(x - 1, y - 1, 3, 3, AMBER);
    }
    let (x, y) = plot(app.gps_lat, app.gps_lon);
    lcd.fill(x - 3, y - 3, 7, 7, BLUE);
    // Scale bar: metres across half the map width.
    let half_m = (span as i64 * 111_195 / 10_000_000 / 2) as u32;
    let bar_m = if half_m > 5_000 { 5_000 } else if half_m > 1_000 { 1_000 } else { 200 };
    let bar_px = ((bar_m as i64 * (map_w / 2) as i64 * 10_000_000) / (span as i64 * 111_195).max(1)) as i32;
    lcd.fill(16, bot - 14, bar_px.clamp(8, 80), 2, TEXT);
    let mut scale = Buf::<16>::new();
    if bar_m >= 1000 {
        let _ = uwrite!(scale, "{} km", bar_m / 1000);
    } else {
        let _ = uwrite!(scale, "{} m", bar_m);
    }
    w::field(lcd, 16, 80, bot - 32, bot - 16, bot - 18, scale.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
    let _ = H;
}

fn stroke(lcd: &mut impl Panel, mut x0: i32, mut y0: i32, x1: i32, y1: i32, c: u16) {
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    for _ in 0..240 {
        lcd.fill(x0, y0, 1, 1, c);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn close_tick(mut s: SigScan, app: &mut App, live: &LiveAll) {
    let slot = app.active;
    let lv = live.slots[slot as usize];
    if s.page == 23 {
        if lv.rssi_raw > s.rssi {
            s.rssi = lv.rssi_raw;
        }
        app.screen = Screen::ScanSig(s);
        return;
    }
    // 6 m is below the counter's 64 MHz floor, so that band uses the scan engine's fast pass.
    let six = app.prefs.cc_bands & 1 != 0;
    if let ferrite_core::msg::ModeLive::Probe { freq, rssi, tone } = live.mode {
        if freq != 0 && rssi >= app.prefs.cc_dbm && !app.prefs.ignored(freq) && crate::screens::probe::countable(freq) {
            s.page = 23;
            s.hold = freq;
            s.rssi = rssi;
            s.since = app.now;
            close_alert(app, freq, rssi, tone);
            app.screen = Screen::ScanSig(s);
            return;
        }
    }
    if six && s.close_look {
        if lv.held && lv.freq != 0 && lv.rssi_raw >= app.prefs.cc_dbm {
            app.out.push(RadioCmd::Scan { slot, on: false });
            s.page = 23;
            s.hold = lv.freq;
            s.rssi = lv.rssi_raw;
            close_alert(app, lv.freq, lv.rssi_raw, 0);
            app.screen = Screen::ScanSig(s);
            return;
        }
        if !lv.scanning && app.now.wrapping_sub(s.since) > 800 {
            s.close_look = false;
            app.sigint_tuned = false;
        } else {
            app.screen = Screen::ScanSig(s);
            return;
        }
    }
    // The 6 m look runs first so the flag is set on the opening tick, then the counter takes the rest.
    if six && s.seg == 0 && !s.close_look {
        if app.sigint_tuned {
            app.out.push(RadioCmd::Counter(false));
            app.sigint_tuned = false;
        }
        let prefs = app.prefs;
        start_range(
            app,
            slot,
            sigint::Segment { lo: ferrite_core::freq::mhz(50), hi: ferrite_core::freq::mhz(54) - 2_000, step: 2_000, am: false },
            &prefs,
        );
        s.close_look = true;
        s.seg = 1;
        s.since = app.now;
        app.sigint_tuned = true;
        app.screen = Screen::ScanSig(s);
        return;
    }
    if !app.sigint_tuned {
        app.out.push(RadioCmd::Counter(true));
        app.sigint_tuned = true;
        s.since = app.now;
    }
    app.screen = Screen::ScanSig(s);
}

fn draw_close(app: &App, lcd: &mut impl Panel, s: SigScan, freq: Freq10, rssi: i16) {
    title(lcd, b"Close Call");
    let f = if s.hold != 0 { s.hold } else { freq };
    w::field(lcd, 8, W - 16, 56, 84, 78, w::freq3(f).as_bytes(), const { &w::st(&TITLE, TEXT, BG, Align::Left) });
    let mut r = Buf::<24>::new();
    let _ = uwrite!(r, "{} dBm  thr {}", rssi, app.prefs.cc_dbm);
    line(lcd, 96, r.as_bytes());
    line(lcd, 120, b"Frequency counter");
    line(lcd, 140, b"6 m uses the fast pass");
    let _ = s;
}

fn draw_close_alert(app: &App, lcd: &mut impl Panel, s: SigScan, rssi: i16, tone: u16) {
    title(lcd, b"CLOSE CALL");
    w::field(lcd, 8, W - 16, 56, 84, 78, w::freq3(s.hold).as_bytes(), const { &w::st(&TITLE, AMBER, BG, Align::Left) });
    let mut r = Buf::<28>::new();
    let _ = uwrite!(r, "{} dBm peak {}", rssi, s.rssi);
    line(lcd, 96, r.as_bytes());
    let mut tone_b = Buf::<16>::new();
    crate::slot::tone_text(tone, &mut tone_b);
    if tone_b.is_empty() {
        tone_b.set(b"no tone yet");
    }
    line(lcd, 120, tone_b.as_bytes());
    line(lcd, 148, ferrite_core::places::shown(app.prefs.pack, s.hold).as_bytes());
    line(lcd, 176, b"Logged as CLOSE CALL");
    if app.prefs.cc_dnd {
        line(lcd, 200, b"Do not disturb");
    }
}

fn draw_close_set(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Close Call set");
    let bands = app.prefs.cc_bands;
    let rows: [Buf<28>; 7] = [
        {
            let mut b = Buf::new();
            let _ = uwrite!(b, "Threshold {} dBm", app.prefs.cc_dbm);
            b
        },
        {
            let mut b = Buf::new();
            let _ = uwrite!(b, "Ham {}", if bands & 1 != 0 { "on" } else { "off" });
            b
        },
        {
            let mut b = Buf::new();
            let _ = uwrite!(b, "Air {}", if bands & 2 != 0 { "on" } else { "off" });
            b
        },
        {
            let mut b = Buf::new();
            let _ = uwrite!(b, "VHF {}", if bands & 4 != 0 { "on" } else { "off" });
            b
        },
        {
            let mut b = Buf::new();
            let _ = uwrite!(b, "UHF {}", if bands & 8 != 0 { "on" } else { "off" });
            b
        },
        {
            let mut b = Buf::new();
            b.set(if app.prefs.cc_prio { b"Priority on" } else { b"Priority off" });
            b
        },
        {
            let mut b = Buf::new();
            b.set(if app.prefs.cc_dnd { b"Quiet on" } else { b"Quiet off" });
            b
        },
    ];
    for (i, row) in rows.iter().enumerate() {
        let y = 50 + i as i32 * 24;
        let color = if i as u16 == s.sel { BLUE } else { TEXT };
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, row.as_bytes(), &w::st(&BODY, color, BG, Align::Left));
    }
}

fn adjust_close(app: &mut App, sel: u16, up: bool) {
    match sel {
        0 => {
            let v = app.prefs.cc_dbm;
            app.prefs.cc_dbm = if up { (v + 5).min(-40) } else { (v - 5).max(-90) };
        }
        1..=4 => {
            let bit = 1u8 << (sel - 1);
            app.prefs.cc_bands ^= bit;
            if app.prefs.cc_bands == 0 {
                app.prefs.cc_bands = bit;
            }
        }
        5 => app.prefs.cc_prio = !app.prefs.cc_prio,
        _ => app.prefs.cc_dnd = !app.prefs.cc_dnd,
    }
    let _ = up;
    app.prefs.dirty = true;
}
