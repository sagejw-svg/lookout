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
#[derive(Clone, Copy, Debug, Hash)]
#[cfg_attr(test, derive(PartialEq, Eq))]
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
    /// Frequency the band view was on before `*` jumped to a peak. 0 when the view has not jumped.
    pub jump_back: Freq10,
    /// Mode to put back with [`SigScan::jump_back`].
    pub jump_mode: u8,
    /// When the carrier dropped during Listen on hit. 0 while the signal is still there.
    pub hang_at: u32,
}

/// Open a scanner page, or refuse it in Low Power Mode when that page would sweep.
pub fn open_checked(app: &mut App, page: u8) -> Option<Screen> {
    if app.low_power() && matches!(page, 0 | 11 | 12 | 13 | 21) {
        app.lpm_refuse();
        return None;
    }
    app.lookout_from = 2;
    app.lookout_menu_sub = true;
    Some(open_page(app, page))
}

/// Open the scanner on `page`. Safe boot refuses the scanner and shows why.
pub fn open_page(app: &mut App, page: u8) -> Screen {
    app.sigint_hold = None;
    app.sigint_tuned = false;
    app.sigint_resume = false;
    app.sigint_from = 0;
    app.scan_skip_n = 0;
    if page == 21 {
        app.v5.close_from = 0;
    }
    // A scan already running on another slot keeps a chip from the activity scan's fast pass.
    for slot in 0..3u8 {
        if slot != app.active {
            app.out.push(RadioCmd::Scan { slot, on: false });
        }
    }
    if page == 25 {
        app.v5.survey_pick = false;
    }
    let map_zoom = page == 18;
    let profile = app.sigint.profile;
    let mut page = if app.safe_boot { 16 } else { page };
    // Leaving and coming back shows the last finished birdie list.
    if page == 12 && app.prefs.birdie_n > 0 {
        page = 14;
    }
    Screen::ScanSig(SigScan {
        at: 0,
        page,
        sel: if map_zoom { 2 } else { 0 },
        hold: 0,
        since: app.now,
        paused: page == 27,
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
        jump_back: 0,
        jump_mode: 0,
        hang_at: 0,
    })
}

/// MENU 0 4 9 1, and the jump list.
pub fn open(app: &mut App) -> Screen {
    // MENU 0 4 9 is the old path. BACK from its tools stays on the old list.
    app.lookout_from = 2;
    app.lookout_menu_sub = false;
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
    // The frequency counter may still be under this screen. Stopping it here would leave
    // that counter off while the App still counts it as the running mode.
    if !app.screen_or_under(|s| matches!(s, Screen::Probe(p) if p.count)) {
        app.out.push(RadioCmd::Counter(false));
    }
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

/// Status-bar name for a Lookout page. The bar shortens a name that does not fit beside the clock.
fn page_title(page: u8) -> &'static [u8] {
    match page {
        0 | 1 | 4 => b"Activity",
        2 | 3 | 7 => b"Hit log",
        5 => b"Profiles",
        6 => b"Busy bands",
        8 => b"Hours",
        9 => b"Settings",
        10 => b"Ignore",
        11 => b"Self-test",
        12..=14 => b"Birdies",
        15 => b"Places",
        16 => b"Safe boot",
        17 => b"GPS",
        18 => b"Map",
        19 => b"Sats",
        20 => b"NMEA",
        21 | 22 | 23 | 42 => b"Close Call",
        24 => b"Lookout tools",
        25 | 26 => b"RDS survey",
        27 => b"Triangulate",
        28 => b"Yagi bearing",
        29 => b"DSC watch",
        30 => b"Repeater",
        31 => b"Overnight",
        32 => b"Summary",
        33 => b"LoRa watch",
        34..=37 => b"Locations",
        38 | 39 | 43 => b"Unattended",
        40 => b"Summary",
        44 => b"Launcher",
        45 => b"More tools",
        46 => b"Spectrum",
        47 => b"Geiger",
        48 => b"Sat passes",
        49 => b"APRS radar",
        50 => b"CW reader",
        51 => b"Trainer",
        52..=57 => super::lookout10::title(page),
        _ => b"Activity",
    }
}

impl View for SigScan {
    fn name(self) -> &'static str {
        "Scan"
    }

    /// Left and Right change a setting, a heading, or the LoRa preset. Without this they are the knob, and the
    /// scanner's knob does nothing.
    fn own_arrows(self) -> bool {
        true
    }

    fn title(self, _app: &App, b: &mut Buf<16>) {
        b.set(page_title(self.page));
    }

    fn key(self, app: &mut App, e: KeyEvent, store: &impl ChannelStore) {
        if self.page == 43 || app.unattended.on || self.page == 40 {
            let long = e.press == Press::Long;
            if matches!(e.press, Press::Short | Press::Repeat | Press::Long) {
                let countdown = self.page == 43 || app.unattended.count != 0;
                let s = super::unattended::key(self, app, e.key, long);
                // Cancel goes home. Putting this page back would leave the countdown on screen.
                if countdown && app.unattended.count == 0 && !app.unattended.on {
                    return;
                }
                if matches!(app.screen, Screen::ScanSig(_)) {
                    app.screen = Screen::ScanSig(s);
                }
            }
            return;
        }
        if e.press == Press::Long && e.key == Key::Digit(3) && (self.page == 2 || self.page == 7) {
            app.sigint.reset_counts();
            app.show_toast(b"Counts reset", b"frequencies kept", false);
            return;
        }
        if !matches!(e.press, Press::Short | Press::Repeat) {
            return;
        }
        if super::lookout_nav::is_page(self.page) {
            let s = super::lookout_nav::key(self, app, e.key, store);
            if !matches!(app.screen, Screen::ScanSig(_)) {
                return;
            }
            if s.page != self.page {
                app.forget(1, 1);
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
        if super::lookout10::is_page(self.page) {
            let s = super::lookout10::key(self, app, e.key, store);
            if !matches!(app.screen, Screen::ScanSig(_)) {
                return;
            }
            if s.page != self.page {
                app.forget(1, 1);
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
        if (34..=37).contains(&self.page) {
            let s = super::spots::key(self, app, e, store);
            if s.page != self.page {
                app.forget(1, 1);
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
        if self.page == 42 {
            let mut s = self;
            match e.key {
                Key::Exit => s.page = 21,
                Key::Down if ferrite_core::closecall::book().n > 0 => {
                    s.sel = super::lookout_nav::step_list(s.sel, ferrite_core::closecall::book().n as u16, true, false);
                }
                Key::Up if ferrite_core::closecall::book().n > 0 => {
                    s.sel = super::lookout_nav::step_list(s.sel, ferrite_core::closecall::book().n as u16, false, false);
                }
                Key::Menu => close_promote(app, store, s.sel),
                Key::Digit(6) => close_ignore_row(app, s.sel),
                _ => {}
            }
            app.screen = Screen::ScanSig(s);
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
            Key::Exit | Key::Up | Key::Menu if s.page == 16 => {
                leave(app);
                app.back();
                return;
            }
            Key::Exit if s.page == 23 => close_resume(app, &mut s),
            Key::Exit if s.page == 21 => {
                if app.lookout_menu_sub && app.v5.close_from == 0 {
                    leave(app);
                    app.lookout_menu_sub = false;
                    app.back();
                    return;
                }
                s.page = match app.v5.close_from {
                    17 | 24 => app.v5.close_from,
                    _ if matches!(app.lookout_from, 0 | 1) && app.lookout_entry == 21 => 44,
                    _ => 0,
                };
                app.sigint_tuned = false;
            }
            Key::Digit(8) if matches!(s.page, 17..=20) => {
                app.v5.close_from = 17;
                s.page = 21;
                s.hold = 0;
                s.close_look = false;
                s.seg = 0;
                app.sigint_tuned = false;
            }
            Key::Exit if s.page == 6 && s.jump_back != 0 => unjump(app, &mut s),
            Key::Menu if s.page == 13 && s.paused => {
                s.page = 14;
                s.sel = 0;
                s.paused = false;
                leave(app);
            }
            Key::Exit | Key::Up if s.page == 13 && s.paused => {
                s.paused = false;
                s.since = app.now;
            }
            Key::Exit | Key::Menu | Key::Up if s.page == 13 => {
                s.paused = true;
            }
            Key::Exit if s.page == 14 => {
                s.page = 12;
                s.sel = 0;
            }
            Key::Exit if matches!(s.page, 18..=20) => {
                s.page = 17;
            }
            Key::Exit if s.page == 17 && matches!(app.lookout_from, 0 | 1) && app.lookout_entry == 17 => {
                leave(app);
                super::lookout_nav::return_up(app, &mut s, 44);
            }
            Key::Exit if s.page == 6 && matches!(app.lookout_from, 0 | 1) && app.lookout_entry == 6 => {
                leave(app);
                super::lookout_nav::return_up(app, &mut s, 44);
            }
            Key::Exit if s.page >= 2 => {
                if app.lookout_menu_sub {
                    leave(app);
                    app.lookout_menu_sub = false;
                    app.back();
                    return;
                }
                if s.page == 9 {
                    s.seg = 0;
                    s.at = 0;
                }
                if app.lookout_up_n > 0 {
                    leave(app);
                    super::lookout_nav::return_up(app, &mut s, 44);
                } else {
                    s.page = 0;
                }
            }
            Key::Exit if matches!(app.lookout_from, 0 | 1) && app.lookout_entry == 0 => {
                leave(app);
                super::lookout_nav::return_up(app, &mut s, 44);
            }
            Key::Exit => {
                leave(app);
                app.back();
                return;
            }
            Key::Digit(1) if s.page == 23 => close_resume(app, &mut s),
            Key::Digit(1) if matches!(s.page, 1 | 4) => resume_hit(app, &mut s, false),
            Key::Digit(1) if matches!(s.page, 0 | 6 | 7 | 8) => s.paused = !s.paused,
            Key::Menu if s.page == 0 => s.paused = !s.paused,
            Key::Up if s.page == 0 => skip_now(app),
            Key::Menu if matches!(s.page, 1 | 4) => resume_hit(app, &mut s, false),
            Key::Menu if s.page == 6 => jump_peak(app, &mut s),
            Key::Up if s.page == 6 => {
                s.page = 7;
                s.sel = 0;
            }
            Key::Digit(2) if s.page == 21 => {
                s.page = 42;
                s.sel = 0;
                app.sigint_tuned = false;
                app.out.push(RadioCmd::Counter(false));
            }
            Key::Menu if s.page == 21 => {
                s.page = 42;
                s.sel = 0;
                app.sigint_tuned = false;
                app.out.push(RadioCmd::Counter(false));
            }
            Key::Up if s.page == 21 => {
                s.page = 22;
                s.sel = 0;
            }
            Key::Menu if s.page == 23 => close_promote(app, store, close_row(s.hold)),
            Key::Up | Key::Digit(6) if s.page == 23 => {
                close_ignore_freq(app, s.hold);
                close_resume(app, &mut s);
            }
            Key::Up if s.page == 14 => {
                let found = app.prefs.birdie;
                for birdie in found.iter().take(app.prefs.birdie_n as usize) {
                    let _ = app.prefs.ignore_add(birdie.0, sigint::TAG_BIRDIE);
                }
                app.prefs.dirty = true;
            }
            Key::Hash | Key::Up | Key::Down if matches!(s.page, 1 | 4) => resume_hit(app, &mut s, false),
            Key::Digit(6) if matches!(s.page, 1 | 4) => resume_hit(app, &mut s, true),
            Key::Digit(7) if matches!(s.page, 1 | 4) => {
                if s.hold != 0 && !app.prefs.ignore_add(s.hold, sigint::TAG_USER) {
                    app.show_toast(b"Ignore list", b"list is full", false);
                } else {
                    app.show_toast(b"Skipped", b"for good", false);
                }
                resume_hit(app, &mut s, false);
            }
            Key::Digit(2) if s.page < 9 && !app.safe_boot => {
                if s.jump_back != 0 {
                    unjump(app, &mut s);
                }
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
                if s.page == 18 {
                    s.sel = 2;
                }
            }
            Key::Digit(5) if matches!(s.page, 0 | 6 | 7 | 8) => {
                if s.jump_back != 0 {
                    unjump(app, &mut s);
                }
                s.page = match s.page {
                    6 => 7,
                    7 => 8,
                    8 => 0,
                    _ => 6,
                };
                s.sel = 0;
            }
            Key::Star if s.page == 6 => jump_peak(app, &mut s),
            Key::Digit(6) if s.page == 3 => {
                if let Some(h) = app.sigint.get(s.sel as usize) {
                    if !app.prefs.ignore_add(h.freq, sigint::TAG_USER) {
                        app.show_toast(b"Ignore list", b"list is full", false);
                    }
                }
            }
            Key::Digit(7) if s.page == 9 => {
                s.page = 34;
                s.sel = 0;
            }
            Key::Digit(8) if s.page == 9 => {
                app.lookout_pick_from = 9;
                s.page = 37;
                s.sel = 0;
            }
            Key::Digit(6) if s.page == 0 => {
                app.lookout_menu_sub = false;
                s.page = 9;
                s.sel = 0;
            }
            Key::Digit(8) if s.page == 0 => {
                app.lookout_from = 1;
                s.page = 44;
                s.sel = 0;
            }
            Key::Menu if s.page == 5 => {
                s.profile = s.sel.min(4) as u8;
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
                app.birdie_run_n = 0;
                app.birdie_run = [(0, 0); sigint::BIRDIE_CAP];
                s.page = 13;
                s.at = 0;
                s.sel = 0;
                s.since = app.now;
                s.prio = false;
                s.paused = false;
                app.sigint_tuned = false;
            }
            Key::Menu if s.page == 13 && s.paused => {
                s.page = 14;
                s.sel = 0;
                s.paused = false;
                leave(app);
            }
            Key::Menu if s.page == 14 => {
                if let Some(&(f, _)) = app.prefs.birdie.get(s.sel as usize).filter(|_| (s.sel as u8) < app.prefs.birdie_n) {
                    let _ = app.prefs.ignore_add(f, sigint::TAG_BIRDIE);
                    app.prefs.dirty = true;
                }
            }
            Key::Digit(7) if s.page == 14 => {
                let found = app.prefs.birdie;
                for birdie in found.iter().take(app.prefs.birdie_n as usize) {
                    let _ = app.prefs.ignore_add(birdie.0, sigint::TAG_BIRDIE);
                }
                app.prefs.dirty = true;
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
            Key::Menu if s.page == 22 => adjust_close(app, s.sel, true),
            Key::Menu if s.page == 3 => {
                if let Some(h) = app.sigint.get(s.sel as usize) {
                    if !app.prefs.ignore_add(h.freq, sigint::TAG_USER) {
                        app.show_toast(b"Ignore list", b"list is full", false);
                    }
                }
            }
            Key::Up if s.page == 3 => {
                s.page = 2;
            }
            Key::Menu if s.page == 8 => {
                s.page = 0;
                s.sel = 0;
            }
            Key::Up if s.page == 8 => {
                s.page = 2;
                s.sel = 0;
            }
            Key::Menu if s.page == 9 => adjust_setting(app, s.sel, true),
            Key::Menu if s.page == 10 => {
                if (s.sel as usize) < app.prefs.ignore_n as usize {
                    app.prefs.ignore_drop(s.sel as usize);
                    let n = app.prefs.ignore_n as u16;
                    s.sel = s.sel.min(n.saturating_sub(1));
                }
            }
            Key::Up if matches!(s.page, 11 | 12) => {
                s.page = 0;
                s.sel = 0;
            }
            Key::Up | Key::Menu if matches!(s.page, 17..=20) => {
                s.page = match s.page {
                    17 => 18,
                    18 => 19,
                    19 => 20,
                    _ => 17,
                };
                if s.page == 18 {
                    s.sel = 2;
                }
            }
            Key::Left | Key::Right if s.page == 18 => {
                let zoom = s.sel.min(5) as i32 + if e.key == Key::Right { 1 } else { -1 };
                s.sel = zoom.clamp(0, 5) as u16;
            }
            Key::Left | Key::Right if s.page == 9 => adjust_setting(app, s.sel, e.key == Key::Right),
            Key::Left | Key::Right if s.page == 22 => adjust_close(app, s.sel, e.key == Key::Right),
            Key::Up | Key::Down if matches!(s.page, 2 | 5 | 7 | 9 | 10 | 14 | 15 | 22) => {
                let n = list_len(app, s.page);
                if n > 0 {
                    s.sel = super::lookout_nav::step_list(s.sel, n, e.key == Key::Down, false);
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
        if self.page == 43 || app.unattended.on {
            super::unattended::supervise(app, live);
            // A step change replaces the screen. The old ScanSig must not write itself back over
            // the segment and frequency the next step just restored.
            // Compare the fields a step change replaces. A derived PartialEq of the whole scan state
            // is kept for the tests only (ferrite#470).
            if !matches!(app.screen, Screen::ScanSig(s) if s.page == self.page && s.seg == self.seg && s.profile == self.profile && s.at == self.at && s.since == self.since) {
                return;
            }
            if self.page == 43 {
                return;
            }
        }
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
            if self.page == 13 && !self.paused {
                birdie_tick(self, app, live);
            }
            return;
        }
        if self.page == 21 || (self.page == 23 && self.hold != 0) {
            close_tick(self, app, live);
            return;
        }
        if self.page == 42 {
            hold_sweep(app, live);
            return;
        }
        if super::lookout_nav::is_page(self.page) {
            super::lookout_nav::tick(self, app, live);
            return;
        }
        if super::lookout10::is_page(self.page) {
            hold_sweep(app, live);
            super::lookout10::tick(self, app, live);
            return;
        }
        if self.page >= 24 {
            if self.page != 31 || !app.v5.night_on {
                hold_sweep(app, live);
            }
            super::lookout5::tick(self, app, live);
            return;
        }
        // `*` on the band view holds the strongest peak. The sweep stays off until BACK.
        if self.jump_back != 0 {
            let slot = app.active;
            let lv = live.slots[slot as usize];
            if lv.scanning {
                app.out.push(RadioCmd::Scan { slot, on: false });
            }
            if self.hold != 0 && lv.freq != self.hold {
                tune(app, slot, Point { freq: self.hold, am: ferrite_core::bandplan::am(self.hold) });
            }
            app.screen = Screen::ScanSig(self);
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
            let listening = listen_wanted(app, s.hold);
            if s.page == 1 && listening {
                // Stay while the slot squelch is open, then the hang. A scan step leaves the BK4829 AF
                // muted until the receive tick decides audio, so the hit is retuned onto the normal path
                // and the receivers are kept awake.
                if app.now.wrapping_sub(app.sigint_awake) >= 1000 {
                    app.sigint_awake = app.now;
                    app.out.push(RadioCmd::Activity);
                }
                // A carrier flag that never drops used to hold the listen open. Squelch is the audio.
                let present = lv.squelch_open;
                if present {
                    s.hang_at = 0;
                } else if s.hang_at == 0 {
                    s.hang_at = app.now;
                }
                let hung = s.hang_at != 0 && app.now.wrapping_sub(s.hang_at) >= app.prefs.listen_hang_ms as u32;
                // Listen-on-hit still yields after a long dwell so a stuck squelch cannot park the sweep.
                let overdue = waited >= 20_000;
                if (waited >= sigint::DWELL_MS && hung) || overdue {
                    if ferrite_core::bandplan::am(s.hold) {
                        finish_hit(app, &mut s, 0);
                    } else {
                        s.page = 4;
                        s.since = app.now;
                        s.hang_at = 0;
                    }
                }
            } else if s.page == 1 && waited >= sigint::DWELL_MS {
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
        let accepted = (radio_hit || test_hit) && on_segment(app, s, lv.freq) && !app.prefs.ignored(lv.freq) && !session_skipped(app, lv.freq);
        if accepted {
            app.out.push(RadioCmd::Scan { slot, on: false });
            s.page = 1;
            s.hold = lv.freq;
            s.since = app.now;
            app.sigint_open_at = app.now;
            s.rssi = lv.rssi_raw;
            s.dtmf = [0; 8];
            s.dtmf_n = 0;
            s.hang_at = 0;
            app.sigint_tuned = false;
            if listen_wanted(app, lv.freq) {
                // Scan off leaves the chip on the hit, but the last scan step muted AF until audio is
                // decided. Tune the hit again so the normal receive setup runs, and wake the receivers.
                app.out.push(RadioCmd::Activity);
                app.sigint_awake = app.now;
                app.out.push(RadioCmd::TuneSlot { slot, freq: lv.freq });
                app.out.push(RadioCmd::SlotParam {
                    slot,
                    param: Param::Mode,
                    value: if ferrite_core::bandplan::am(lv.freq) { 2 } else { 0 },
                });
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
        // The engine can hold on a carrier this pass will not stop on. The screen then says Sweeping
        // while the slot stays on that frequency with the squelch open. Leave it and continue.
        if lv.scanning && lv.held && !accepted {
            let slot = app.active;
            app.out.push(RadioCmd::Scan { slot, on: false });
            note_session_skip(app, lv.freq);
            app.sigint_tuned = false;
            app.scan_watch_at = app.now;
            app.screen = Screen::ScanSig(s);
            return;
        }
        if lv.scanning {
            if !s.paused {
                if app.scan_watch_freq != lv.freq {
                    app.scan_watch_freq = lv.freq;
                    app.scan_watch_at = app.now;
                } else if app.now.wrapping_sub(app.scan_watch_at) >= 8_000 && lv.freq != 0 {
                    let slot = app.active;
                    app.out.push(RadioCmd::Scan { slot, on: false });
                    note_session_skip(app, lv.freq);
                    app.sigint_tuned = false;
                    app.scan_watch_at = app.now;
                    app.screen = Screen::ScanSig(s);
                    return;
                }
            }
            // The range engine wraps. A Lookout segment is one pass: a single frequency ends after its
            // listen, and a sweep ends when it comes back to the frequency it started on.
            let seg = if s.prio {
                None
            } else {
                sigint::profile_segment_wx(s.profile(), s.seg, app.prefs.scan_wx)
            };
            let single = s.prio || seg.is_some_and(|g| g.lo == g.hi);
            let start = seg.map(|g| g.lo).unwrap_or(lv.freq);
            if !single && lv.freq != start {
                s.at = 1;
            }
            let quiet = !lv.held && !lv.carrier;
            let listened = app.now.wrapping_sub(s.since) >= 90;
            let wrapped = !single && s.at != 0 && lv.freq == start;
            if quiet && ((single && listened) || wrapped) {
                app.out.push(RadioCmd::Scan { slot, on: false });
                app.sigint_tuned = true;
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
        // The range ended, or has not started. Hand the next segment to the scan engine.
        if core::mem::take(&mut app.sigint_resume) {
            // A held page stopped this segment. Start it again.
        } else if s.prio {
            // A priority listen is not a sweep segment. The segment that was next still runs.
            s.prio = false;
        } else if app.sigint_tuned {
            s.seg = s.seg.wrapping_add(1);
            s.since_prio = s.since_prio.saturating_add(1);
        }
        if sigint::profile_segment_wx(s.profile(), s.seg, app.prefs.scan_wx).is_none() {
            s.seg = 0;
        }
        let seg = if s.since_prio >= app.prefs.priority_every {
            s.since_prio = 0;
            s.prio = true;
            let list = sigint::priority_wx(s.profile(), app.prefs.scan_wx);
            let freq = list[s.seg as usize % list.len().max(1)];
            sigint::Segment { lo: freq, hi: freq, step: 1, am: ferrite_core::bandplan::am(freq) }
        } else {
            s.prio = false;
            let Some(seg) = sigint::profile_segment_wx(s.profile(), s.seg, app.prefs.scan_wx) else { return };
            seg
        };
        let prefs = app.prefs;
        start_range(app, slot, seg, &prefs);
        s.at = 0;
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
        if app.unattended.on && app.v5.dark {
            // The blank frame skips the page clear. Forget it so the summary redraws whole on wake.
            app.forget(R_PAGE, 1);
            app.forget(1, 1);
            lcd.fill(0, 0, W, 320, 0);
            return;
        }
        if app.unattended.on && app.prefs.unattended_screen && !app.unattended.wake {
            // A stable page key: the rotation changes the scan page, and a page change would clear the live view.
            app.page(lcd, 0xC1u8);
            super::unattended::draw_live(app, lcd, lv.freq, lv.rssi_raw);
            return;
        }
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
                .h(&(if matches!(self.page, 40 | 46 | 48 | 49) { 0 } else { lv.freq }))
                .h(&(if matches!(self.page, 40 | 46 | 48 | 49) { 0i16 } else { lv.rssi_raw }))
                .h(&{
                    #[cfg(not(feature = "bench"))]
                    {
                        if self.page == 46 { app.v8.bin } else { 0 }
                    }
                    #[cfg(feature = "bench")]
                    {
                        0u8
                    }
                })
                .h(&{
                    #[cfg(not(feature = "bench"))]
                    {
                        if self.page == 46 { app.v8.swept as u8 } else { 0 }
                    }
                    #[cfg(feature = "bench")]
                    {
                        0u8
                    }
                })
                .h(&(if self.page == 48 { app.sat_data().version() } else { 0 }))
                .h(&(if self.page == 49 { cx.store.data().stations() } else { 0 }))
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
                .h(&app.trail_n)
                .h(&app.gps_used)
                .h(&app.prefs.cc_dbm)
                .h(&ferrite_core::closecall::book().n)
                .h(&app.prefs.cc_hold_ms)
                .h(&app.prefs.gps_log)
                .all(&app.sigint.hours)
                .h(&app.unattended.restart_ask)
                .h(&app.unattended.sort_count)
                .h(&app.sigint.tally())
                .h(&app.unattended.hits)
                .h(&app.unattended.fresh)
                .h(&app.unattended.alerts)
                .h(&app.unattended.why)
                .h(&app.unattended.count)
                .all(&app.unattended.top_f)
                .all(&app.unattended.top_s)
                .get(),
        ) {
            match self.page {
                2 | 7 => draw_list(app, lcd, self, self.page == 7),
                3 => draw_row(app, lcd, self),
                5 => draw_profiles(app, lcd, self),
                6 => draw_bands(app, lcd, self),
                8 => draw_hours(app, lcd),
                9 => draw_settings(app, lcd, self),
                10 => draw_ignore(app, lcd, self),
                11 => draw_selftest(app, lcd, self),
                12 => draw_birdie_prompt(app, lcd),
                13 | 14 => draw_birdies(app, lcd, self),
                15 => draw_packs(lcd, self),
                16 => draw_safe(lcd),
                17 => draw_gps(app, lcd, cx),
                18 => draw_map(app, lcd, self, cx),
                19 => draw_sats(lcd, cx),
                20 => draw_nmea(app, lcd),
                21 => draw_close(app, lcd, self, lv.freq, lv.rssi_raw),
                22 => draw_close_set(app, lcd, self),
                23 => draw_close_alert(app, lcd, self, lv.rssi_raw, tone),
                42 => draw_close_list(app, lcd, self),
                24..=33 | 38 => super::lookout5::draw(app, lcd, self, cx.live),
                39 | 40 | 43 => super::unattended::draw(app, lcd, self, lv.freq, lv.rssi_raw),
                34..=37 => super::spots::draw(app, lcd, self),
                44..=51 => super::lookout_nav::draw(app, lcd, self, cx),
                52..=57 => super::lookout10::draw(app, lcd, self),
                _ => draw_scan(app, lcd, self, lv.freq, lv.rssi_raw, tone, &lv.dtmf),
            }
        }
    }

    fn hints(self, app: &App) -> Hints {
        if app.unattended.on && app.prefs.unattended_screen && !app.unattended.wake {
            return hints!("OK" "Pause", "BACK" "Exit");
        }
        if super::lookout_nav::is_page(self.page) {
            return super::lookout_nav::hints(self);
        }
        if super::lookout10::is_page(self.page) {
            return super::lookout10::hints(self);
        }
        match self.page {
            2 | 7 => hints!("OK" "Open", "BACK" "Back"),
            5 | 15 => hints!("OK" "Use", "BACK" "Back"),
            3 => hints!("OK" "Ignore", "UP" "Log", "BACK" "Back"),
            6 => hints!("OK" "Peak", "UP" "Next", "BACK" "Back"),
            8 => hints!("OK" "Next", "UP" "Log", "BACK" "Back"),
            9 => hints!("OK" "Change", "BACK" "Back"),
            10 => hints!("OK" "Drop", "BACK" "Back"),
            14 => hints!("OK" "Add", "UP" "All", "BACK" "Done"),
            11 | 12 => hints!("OK" "Start", "BACK" "Back"),
            13 if self.paused => hints!("OK" "Stop", "UP" "Keep", "BACK" "Scan"),
            13 => hints!("OK" "Stop", "BACK" "Stop"),
            16 => hints!("BACK" "Back"),
            17 => hints!("OK" "Pack", "UP" "Next", "BACK" "Back"),
            18 => hints!("OK" "Next", LR "Zoom", "BACK" "Back"),
            19 | 20 => hints!("OK" "Next", "BACK" "Back"),
            21 => hints!("OK" "List", "UP" "Set", "BACK" "Back"),
            22 => hints!("OK" "Change", "BACK" "Back"),
            23 => hints!("OK" "Save", "UP" "Ignore", "BACK" "Cont"),
            42 => hints!("OK" "Save", "BACK" "Back"),
            33 => hints!("OK" "Next", LR "Preset", "BACK" "Back"),
            38 if self.sel == 0 => hints!("OK" "Start", "BACK" "Back"),
            38 => hints!("OK" "Set", "BACK" "Back"),
            40 if app.unattended.restart_ask => hints!("OK" "Yes", "BACK" "Exit"),
            40 => hints!("OK" "Listen", "UP" "Move", "BACK" "Exit"),
            43 => hints!("OK" "Cancel", "BACK" "Cancel"),
            24 => hints!("OK" "Go", "BACK" "Back"),
            25 if app.v5.survey_on => hints!("OK" "Stop", "BACK" "Back"),
            25 if app.v5.survey_pick && self.sel < app.v5.station_n as u16 => hints!("OK" "Open", "BACK" "Back"),
            25 => hints!("OK" "Start", "BACK" "Back"),
            26 => hints!("BACK" "Back"),
            27 if self.paused => hints!("OK" "Start", "BACK" "Back"),
            27 => hints!("OK" "Hold", "BACK" "Back"),
            28 => hints!("OK" "Sweep", "BACK" "Back"),
            29 => hints!("OK" "Listen", "BACK" "Back"),
            30 => hints!("OK" "Save", "BACK" "Back"),
            31 => hints!("OK" "Start", "BACK" "Back"),
            32 => hints!("BACK" "Back"),
            34 => hints!("OK" "Edit", "BACK" "Back"),
            35 | 36 => hints!("OK" "Open", "BACK" "Back"),
            37 => hints!("OK" "Use", "BACK" "Back"),
            1 | 4 => hints!("OK" "Cont", "UP" "Skip", "BACK" "Exit"),
            _ if self.paused => hints!("OK" "Cont", "UP" "Skip", "BACK" "Exit"),
            _ => hints!("OK" "Pause", "UP" "Skip", "BACK" "Exit"),
        }
    }
}

/// Stop the range scan while a page is not sweeping. The same segment starts again when the sweep resumes.
pub(crate) fn hold_sweep(app: &mut App, live: &LiveAll) {
    let slot = app.active;
    if live.slots[slot as usize].scanning {
        app.out.push(RadioCmd::Scan { slot, on: false });
        // The survey and the other tools share `sigint_tuned`. Clearing it here dropped the survey's
        // tune. The sweep restarts the same segment from `sigint_resume` instead.
        app.sigint_resume = true;
    }
}

/// The radio is on the range the sweep last handed to the scan engine.
fn on_segment(app: &App, s: SigScan, freq: Freq10) -> bool {
    if freq == 0 {
        return false;
    }
    if !app.prefs.scan_wx && sigint::wx_freq(freq) {
        return false;
    }
    if s.prio {
        let list = sigint::priority_wx(s.profile(), app.prefs.scan_wx);
        return list[s.seg as usize % list.len().max(1)] == freq;
    }
    sigint::profile_segment_wx(s.profile(), s.seg, app.prefs.scan_wx).is_some_and(|seg| freq >= seg.lo && freq <= seg.hi)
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
    let from = core::mem::take(&mut app.sigint_from);
    let start = if from >= seg.lo && from <= seg.hi { from } else { seg.lo };
    app.out.push(RadioCmd::TuneSlot { slot, freq: start });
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
    for &f in app.scan_skip.iter().take(app.scan_skip_n as usize) {
        if f >= seg.lo && f <= seg.hi && skips < ferrite_core::msg::RANGE_SKIPS {
            app.out.push(RadioCmd::ScanRangeSet { slot, what: RANGE_SKIP, f });
            skips += 1;
        }
    }
    app.out.push(RadioCmd::ScanResume { slot, code: 1 });
    app.out.push(RadioCmd::Scan { slot, on: true });
}

/// `*` on the band bars: tune the active slot, in receive, to the strongest peak above the floor.
fn jump_peak(app: &mut App, s: &mut SigScan) {
    let floor = if s.floor_seen { s.floor } else { sigint::FLOOR_START };
    let Some((freq, rssi)) = app.sigint.strongest_peak(&app.prefs, s.profile().bands_wx(app.prefs.scan_wx), floor) else {
        app.show_toast(b"No signal", b"", false);
        return;
    };
    let slot = app.active;
    if s.jump_back == 0 {
        s.jump_back = app.slot(slot).freq();
        s.jump_mode = app.slot(slot).cfg().mode;
    }
    app.out.push(RadioCmd::Scan { slot, on: false });
    tune(app, slot, Point { freq, am: ferrite_core::bandplan::am(freq) });
    s.hold = freq;
    s.rssi = rssi;
    s.paused = true;
    let mut line = Buf::<20>::new();
    let _ = uwrite!(line, "Tuned ");
    line.push(w::freq3(freq).as_bytes());
    line.push(b" ");
    line.push(w::s_text(rssi).as_bytes());
    app.show_toast(line.as_bytes(), b"", false);
}

/// BACK after a jump: the frequency the band view was on, and the sweep again.
fn unjump(app: &mut App, s: &mut SigScan) {
    let slot = app.active;
    let freq = s.jump_back;
    let mode = s.jump_mode;
    s.jump_back = 0;
    s.jump_mode = 0;
    s.hold = 0;
    s.paused = false;
    if freq != 0 {
        app.out.push(RadioCmd::TuneSlot { slot, freq });
        app.out.push(RadioCmd::SlotParam { slot, param: Param::Mode, value: mode as i32 });
    }
    app.sigint_tuned = false;
    app.sigint_resume = true;
}

/// Listen on hit is on, the hit is analog, and a dark or unattended screen has not been left silent.
/// An unattended watch stays quiet unless Listen dark is on. Listen dark plays real hits and never FM broadcast.
pub fn listen_wanted(app: &App, freq: Freq10) -> bool {
    if !app.prefs.listen_hit || app.prefs.data_hit(freq) {
        return false;
    }
    if app.unattended.on || app.v5.dark {
        return app.prefs.listen_dark && ferrite_core::bandplan::listen_dark_ok(freq);
    }
    true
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

/// True when this session already skipped `f`. Not saved.
fn session_skipped(app: &App, f: Freq10) -> bool {
    app.scan_skip[..app.scan_skip_n as usize].iter().any(|&hz| hz.abs_diff(f) <= 500)
}

/// Leave a hit or a pause and let the sweep continue. `session` also skips this frequency until the next scan restart or power cycle.
fn resume_hit(app: &mut App, s: &mut SigScan, session: bool) {
    if session && s.hold != 0 && !session_skipped(app, s.hold) {
        if (app.scan_skip_n as usize) < app.scan_skip.len() {
            app.scan_skip[app.scan_skip_n as usize] = s.hold;
            app.scan_skip_n += 1;
            app.show_toast(b"Skipped", b"until scan restart", false);
        } else {
            app.show_toast(b"Skip list", b"session list full", false);
        }
    }
    s.paused = false;
    if matches!(s.page, 1 | 4) {
        finish_hit(app, s, 0);
    }
}

fn note_session_skip(app: &mut App, freq: Freq10) {
    if freq == 0 || session_skipped(app, freq) {
        return;
    }
    if (app.scan_skip_n as usize) < app.scan_skip.len() {
        app.scan_skip[app.scan_skip_n as usize] = freq;
        app.scan_skip_n += 1;
    }
}

fn finish_hit(app: &mut App, s: &mut SigScan, tone: u16) {
    let open_s = app.now.wrapping_sub(app.sigint_open_at) / 1000;
    log_hit(app, s.hold, s.rssi, tone, &s.dtmf, s.dtmf_n);
    app.sigint.add_open(s.hold, open_s);
    let slot = app.active;
    app.out.push(RadioCmd::Scan { slot, on: false });
    let hit = s.hold;
    s.page = 0;
    s.hold = 0;
    s.hang_at = 0;
    app.scan_watch_freq = 0;
    app.scan_watch_at = app.now;
    // Stay in this segment and continue above the hit. Restarting at the low end lets a steady
    // carrier there hide every frequency above it. Continue leaves the session skip list alone;
    // digit 6 is the skip.
    if !s.prio {
        let seg = sigint::profile_segment_wx(s.profile(), s.seg, app.prefs.scan_wx);
        let step = seg.map(|g| g.step.max(1)).unwrap_or(1);
        let next = hit.saturating_add(step);
        if seg.is_some_and(|g| next <= g.hi) {
            app.sigint_from = next;
        } else {
            s.seg = s.seg.wrapping_add(1);
            app.sigint_from = 0;
        }
        s.at = 1;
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
    let place = app.prefs.pack;
    if app.prefs.gps_log && app.gps_ok {
        hit.gps = true;
        hit.lat = app.gps_lat;
        hit.lon = app.gps_lon;
    }
    if app.sigint.note_at(hit, place) && !(close && app.prefs.cc_dnd) {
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
    close_note(app, freq, rssi, tone);
}

fn close_note(app: &App, freq: Freq10, rssi: i16, tone: u16) {
    if freq == 0 || app.safe_boot {
        return;
    }
    let shown = ferrite_core::places::shown(app.prefs.pack, freq);
    let mut label = [0u8; 16];
    let text = shown.as_bytes();
    let n = text.len().min(16);
    label[..n].copy_from_slice(&text[..n]);
    ferrite_core::closecall::book_mut().note(ferrite_core::closecall::Hit {
        freq,
        tone,
        rssi,
        time_s: app.now / 1000,
        mode: app.slot(app.active).cfg().mode,
        label,
        label_n: n as u8,
    });
}

fn close_listen(app: &mut App, slot: u8, freq: Freq10) {
    app.out.push(RadioCmd::Counter(false));
    app.out.push(RadioCmd::Scan { slot, on: false });
    if app.sigint_hold.is_none() {
        app.sigint_hold = Some((slot, app.slot(slot).freq(), app.slot(slot).cfg().mode));
    }
    app.out.push(RadioCmd::TuneSlot { slot, freq });
    app.out.push(RadioCmd::Activity);
    app.sigint_tuned = true;
    app.sigint_awake = app.now;
}

fn close_resume(app: &mut App, s: &mut SigScan) {
    app.close_skip = s.hold;
    s.page = if s.prio { 0 } else { 21 };
    s.hold = 0;
    s.prio = false;
    app.sigint_tuned = false;
    app.out.push(RadioCmd::Counter(false));
}

fn close_row(freq: Freq10) -> u16 {
    ferrite_core::closecall::book()
        .hits
        .iter()
        .take(ferrite_core::closecall::book().n as usize)
        .position(|h| h.freq.abs_diff(freq) <= 500)
        .unwrap_or(0) as u16
}

fn close_ignore_freq(app: &mut App, freq: Freq10) {
    if freq == 0 {
        return;
    }
    if !app.prefs.ignore_add(freq, sigint::TAG_USER) {
        app.show_toast(b"Ignore list", b"list is full", false);
    } else {
        app.prefs.dirty = true;
        app.show_toast(b"Ignored", w::freq3(freq).as_bytes(), false);
    }
}

fn close_ignore_row(app: &mut App, sel: u16) {
    if let Some(hit) = ferrite_core::closecall::book().get(sel as usize) {
        close_ignore_freq(app, hit.freq);
    }
}

fn close_promote(app: &mut App, store: &impl ChannelStore, sel: u16) {
    let Some(hit) = ferrite_core::closecall::book().get(sel as usize) else {
        app.show_toast(b"Close Call", b"nothing to save", false);
        return;
    };
    let Some(num) = store.free_num(1, 1) else {
        app.show_toast(b"Close Call", b"no free memory", false);
        return;
    };
    let mut name = [0u8; 16];
    let label = hit.label();
    let n = if label.is_empty() { 0 } else { label.len().min(16) };
    if n == 0 {
        name[..2].copy_from_slice(b"CC");
    } else {
        name[..n].copy_from_slice(&label[..n]);
    }
    let mut cfg = crate::slot::DEFAULT_CFG;
    cfg.mode = hit.mode;
    cfg.rx_tone = hit.tone;
    cfg.tx_tone = hit.tone;
    let flags = if ferrite_core::lookout5::ham_tx(hit.freq) { 0 } else { crate::chan::FLAG_RX_ONLY };
    let ch = crate::chan::Channel { num, zone: crate::chan::NO_ZONE, rx: hit.freq, name, cfg, flags, tones: 0 };
    app.write(crate::chan::ChanWrite::Put { ch, from: None });
    let mut body = Buf::<16>::new();
    let _ = uwrite!(body, "CH {}", num + 1);
    app.show_toast(b"Saved", body.as_bytes(), false);
}

fn skip_now(app: &mut App) {
    let freq = app.slot(app.active).freq();
    if freq == 0 || session_skipped(app, freq) {
        return;
    }
    if (app.scan_skip_n as usize) < app.scan_skip.len() {
        app.scan_skip[app.scan_skip_n as usize] = freq;
        app.scan_skip_n += 1;
        app.show_toast(b"Skipped", b"until scan restart", false);
    }
}

fn draw_close_list(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Close Call");
    let book = ferrite_core::closecall::book();
    if app.store_ro {
        line(lcd, 44, b"Not saved: bringup build");
    }
    if book.n == 0 {
        line(lcd, 72, b"No Close Call hits");
        return;
    }
    let top = if app.store_ro { 68 } else { 48 };
    let vis = 7u16;
    let start = super::lookout_nav::window_start(s.sel, book.n as u16, vis);
    for row in 0..vis {
        let i = start + row;
        let Some(hit) = book.get(i as usize) else { break };
        let y = top + row as i32 * 24;
        let mut text = Buf::<28>::new();
        text.push(w::freq3(hit.freq).as_bytes());
        let _ = uwrite!(text, " {}", hit.rssi);
        let (fg, bg) = super::lookout_nav::pick_colors(i == s.sel);
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, text.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
    }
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
    // Title on the left and the sweep word on the right. A full-width title cleared the right side first.
    w::field(lcd, 8, 108, 24, 44, 40, b"Activity", const { &w::st(&BODY_B, TEXT, BG, Align::Left) });
    w::field(lcd, 120, W - 128, 24, 44, 40, head, const { &w::st(&BODY, SUB, BG, Align::Right) });
    w::field(lcd, 8, W - 16, 48, 76, 70, w::freq3(f).as_bytes(), const { &w::st(&TITLE, TEXT, BG, Align::Left) });
    scan_row(lcd, 84, b"Band", s.profile().name().as_bytes());
    scan_row(lcd, 104, b"Label", ferrite_core::places::shown(app.prefs.pack, f).as_bytes());
    let mut level = Buf::<16>::new();
    let _ = uwrite!(level, "{} dBm", rssi);
    scan_row(lcd, 124, b"Level", level.as_bytes());
    let fill = ((rssi as i32 + 120).clamp(0, 80) * 140 / 80).max(1);
    let bar = if rssi > -80 { GREEN } else { BLUE };
    lcd.fill(88, 146, fill, 8, bar);
    if fill < 140 {
        lcd.fill(88 + fill, 146, 140 - fill, 8, LINE);
    }
    let mut tone_b = Buf::<16>::new();
    let shown_tone = if s.page == 4 { tone } else { 0 };
    crate::slot::tone_text(shown_tone, &mut tone_b);
    if tone_b.is_empty() {
        tone_b.set(if s.page == 4 { b"searching" } else { b"listening" });
    }
    scan_row(lcd, 162, b"Tone", tone_b.as_bytes());
    let mut d = Buf::<16>::new();
    if dtmf.is_empty() {
        d.set(b"none");
    } else {
        for i in 0..dtmf.len().min(8) {
            d.push(&[dtmf.char(i)]);
        }
    }
    scan_row(lcd, 182, b"DTMF", d.as_bytes());
    let mut foot = Buf::<28>::new();
    if app.prefs.birdie_at(f) {
        foot.set(b"birdie");
    } else if app.prefs.ignored(f) {
        foot.set(b"ignored");
    } else {
        let _ = uwrite!(foot, "{}", app.sigint.len());
    }
    scan_row(lcd, 202, b"Logged", foot.as_bytes());
    let mut est = Buf::<28>::new();
    let left = sigint::profile_len_wx(s.profile(), app.prefs.scan_wx).saturating_sub(s.at);
    let secs = left as u32 * sigint::STEP_MS / 1000;
    let batt = app.batt_pct();
    if batt == 255 {
        let _ = uwrite!(est, "{} s", secs);
    } else {
        let _ = uwrite!(est, "{} s  bat {}%", secs, batt);
    }
    scan_row(lcd, 222, b"Pass", est.as_bytes());
}

fn scan_row(lcd: &mut impl Panel, y: i32, label: &[u8], value: &[u8]) {
    w::field(lcd, 8, 72, y, y + 18, y + 14, label, const { &w::st(&BODY, SUB, BG, Align::Left) });
    w::field(lcd, 88, W - 96, y, y + 18, y + 14, value, const { &w::st(&BODY, TEXT, BG, Align::Left) });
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
        let mut line = Buf::<32>::new();
        line.push(w::freq3(h.freq).as_bytes());
        let _ = uwrite!(line, " x{} {}s", h.count, h.open_s);
        let on = i == s.sel as usize;
        let (fg, bg) = if on {
            super::lookout_nav::pick_colors(true)
        } else if h.fresh {
            (AMBER, BG)
        } else {
            (TEXT, BG)
        };
        let st = w::st(&BODY, fg, bg, Align::Left);
        w::field(lcd, 8, 156, y, y + 18, y + 14, line.as_bytes(), &st);
        w::field(
            lcd,
            168,
            64,
            y,
            y + 18,
            y + 14,
            if h.fresh { b"NEW" } else { b"" },
            &w::st(&BODY_B, if on { fg } else { AMBER }, bg, Align::Right),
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
        ferrite_core::places::shown(app.sigint.place(s.sel as usize), h.freq).as_bytes(),
        const { &w::st(&BODY_B, AMBER, BG, Align::Left) },
    );
    let mut place = [0u8; 16];
    let place_name = ferrite_core::spots::active_bytes(app.sigint.place(s.sel as usize), &mut place);
    w::field(lcd, 8, W - 16, w::HINT_Y - 20, w::HINT_Y, w::HINT_Y - 4, place_name, const { &w::st(&BODY, SUB, BG, Align::Left) });
    let mut line = Buf::<40>::new();
    let _ = uwrite!(line, "x{}  {}s  peak {} dBm", h.count, h.open_s, h.rssi);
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

fn draw_profiles(app: &App, lcd: &mut impl Panel, s: SigScan) {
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
        let y = 52 + i as i32 * 32;
        let (fg, bg) = super::lookout_nav::pick_colors(i as u16 == s.sel);
        let st = w::st(&BODY_B, fg, bg, Align::Left);
        w::field(lcd, 8, 120, y, y + 22, y + 18, p.name().as_bytes(), &st);
        let n = sigint::profile_len_wx(*p, app.prefs.scan_wx);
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
            &w::st(&BODY, if i as u16 == s.sel { fg } else { SUB }, bg, Align::Right),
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
    let bands = s.profile().bands_wx(app.prefs.scan_wx);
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
        5 => 5,
        9 => 6,
        10 => app.prefs.ignore_n as u16,
        14 => app.prefs.birdie_n as u16,
        15 => 7,
        22 => 8,
        42 => ferrite_core::closecall::book().n as u16,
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
        2 => {
            let p = app.prefs.priority_every;
            app.prefs.priority_every = if up { (p + 1).min(32) } else { p.saturating_sub(1).max(4) };
        }
        3 => {
            app.prefs.scan_wx = !app.prefs.scan_wx;
        }
        4 => {
            app.prefs.listen_hit = !app.prefs.listen_hit;
        }
        _ => {
            let hang = app.prefs.listen_hang_ms;
            app.prefs.listen_hang_ms = if up {
                (hang + 1000).min(10_000)
            } else {
                hang.saturating_sub(1000).max(1000)
            };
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
    if app.sigint_tuned && app.now.wrapping_sub(s.since) < sigint::BIRDIE_STEP_MS {
        return;
    }
    if app.sigint_tuned {
        if let Some(p) = sigint::birdie_point(s.at) {
            if lv.freq == p.freq && lv.rssi_raw >= -95 {
                if s.sel == 0 {
                    birdie_note_run(app, p.freq, lv.rssi_raw);
                } else if let Some(slotb) = app.birdie_run[..app.birdie_run_n as usize]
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
            for &(freq, rssi) in &app.birdie_run[..app.birdie_run_n as usize] {
                if rssi < -500 {
                    kept[n as usize] = (freq, rssi + 1000);
                    n += 1;
                }
            }
            app.prefs.birdie = kept;
            app.prefs.birdie_n = n;
            app.prefs.dirty = true;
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
        let y = 44 + i as i32 * 20;
        let (fg, bg) = super::lookout_nav::pick_colors(i == s.sel as usize);
        w::field(lcd, 8, 120, y, y + 18, y + 14, name, &w::st(&BODY, fg, bg, Align::Left));
        let mut line = Buf::<16>::new();
        let _ = uwrite!(line, "{} ", val);
        line.push(unit);
        w::field(lcd, 120, 110, y, y + 18, y + 14, line.as_bytes(), &w::st(&BODY, fg, bg, Align::Right));
    }
    let extra = [
        (b"Scan WX".as_slice(), if app.prefs.scan_wx { b"On".as_slice() } else { b"Off".as_slice() }),
        (b"Listen".as_slice(), if app.prefs.listen_hit { b"On".as_slice() } else { b"Off".as_slice() }),
    ];
    for (i, (name, val)) in extra.iter().enumerate() {
        let y = 44 + (3 + i as i32) * 20;
        let (fg, bg) = super::lookout_nav::pick_colors(s.sel as usize == 3 + i);
        w::field(lcd, 8, 120, y, y + 18, y + 14, name, &w::st(&BODY, fg, bg, Align::Left));
        w::field(lcd, 120, 110, y, y + 18, y + 14, val, &w::st(&BODY, fg, bg, Align::Right));
    }
    let y = 44 + 5 * 20;
    let (fg, bg) = super::lookout_nav::pick_colors(s.sel == 5);
    w::field(lcd, 8, 120, y, y + 18, y + 14, b"Hang", &w::st(&BODY, fg, bg, Align::Left));
    let mut hang = Buf::<8>::new();
    let _ = uwrite!(hang, "{} s", app.prefs.listen_hang_ms / 1000);
    w::field(lcd, 120, 110, y, y + 18, y + 14, hang.as_bytes(), &w::st(&BODY, fg, bg, Align::Right));
    w::field(lcd, 8, W - 16, 168, 186, 182, b"Left/Right changes", const { &w::st(&BODY, SUB, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 188, 206, 202, b"3 resets defaults", const { &w::st(&BODY, SUB, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 208, 226, 222, b"7 locations  8 picker", const { &w::st(&BODY, SUB, BG, Align::Left) });
}

fn draw_ignore(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Ignore list");
    if app.prefs.ignore_n == 0 {
        w::field(lcd, 8, W - 16, 60, 80, 76, b"Nothing ignored", const { &w::st(&BODY, SUB, BG, Align::Left) });
        return;
    }
    let vis = 7u16;
    let start = super::lookout_nav::window_start(s.sel, app.prefs.ignore_n as u16, vis);
    for row in 0..vis {
        let i = (start + row) as usize;
        let y = 48 + row as i32 * 24;
        if i >= app.prefs.ignore_n as usize {
            break;
        }
        let (f, tag) = app.prefs.ignore[i];
        let mut line = Buf::<24>::new();
        line.push(w::freq3(f).as_bytes());
        line.push(if tag == sigint::TAG_BIRDIE { b" birdie" } else { b" ignore" });
        let (fg, bg) = super::lookout_nav::pick_colors(i as u16 == s.sel);
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, line.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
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

fn birdie_note_run(app: &mut App, f: Freq10, rssi: i16) {
    if app.birdie_run[..app.birdie_run_n as usize]
        .iter()
        .any(|(hz, _)| hz.abs_diff(f) <= 500)
    {
        return;
    }
    if (app.birdie_run_n as usize) < sigint::BIRDIE_CAP {
        app.birdie_run[app.birdie_run_n as usize] = (f, rssi);
        app.birdie_run_n += 1;
    }
}

/// Points in one birdie sweep, and the seconds left for both sweeps from `at` on sweep `pass`.
pub fn birdie_eta(pass: u16, at: u16) -> (u16, u16, u32) {
    let len = sigint::birdie_len().max(1);
    let done = pass as u32 * len as u32 + at as u32;
    let total = len as u32 * 2;
    let pct = (done.min(total) * 100 / total) as u16;
    let left_ms = total.saturating_sub(done) * sigint::BIRDIE_STEP_MS;
    (len, pct, left_ms.div_ceil(1000))
}

fn draw_birdie_prompt(app: &App, lcd: &mut impl Panel) {
    title(lcd, b"Birdie search");
    w::field(lcd, 8, W - 16, 48, 68, 64, b"1 Remove antenna /", const { &w::st(&BODY, TEXT, BG, Align::Left) });
    w::field(lcd, 8, W - 16, 70, 90, 86, b"dummy load, OK to start", const { &w::st(&BODY, TEXT, BG, Align::Left) });
    let (_, _, eta) = birdie_eta(0, 0);
    let mut line = Buf::<24>::new();
    let _ = uwrite!(line, "Both sweeps about {} s", eta);
    w::field(lcd, 8, W - 16, 100, 120, 116, line.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
    if app.store_ro {
        w::field(lcd, 8, W - 16, 128, 148, 144, b"Not saved: bringup build", const { &w::st(&BODY, SUB, BG, Align::Left) });
    }
}

fn draw_birdies(app: &App, lcd: &mut impl Panel, s: SigScan) {
    if s.page == 13 && s.paused {
        title(lcd, b"Birdie search");
        w::field(lcd, 8, W - 16, 56, 76, 72, b"Stop search?", const { &w::st(&BODY, TEXT, BG, Align::Left) });
        w::field(lcd, 8, W - 16, 84, 104, 100, b"OK=stop BACK=keep going", const { &w::st(&BODY, SUB, BG, Align::Left) });
        return;
    }
    if s.page == 13 {
        title(lcd, b"Birdie search");
        let (len, pct, eta) = birdie_eta(s.sel, s.at);
        let mut head = Buf::<24>::new();
        let _ = uwrite!(head, "Sweep {} of 2  {}%", s.sel + 1, pct);
        w::field(lcd, 8, W - 16, 44, 64, 60, head.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
        let freq = sigint::birdie_point(s.at.min(len.saturating_sub(1))).map(|p| p.freq).unwrap_or(0);
        let mut now = Buf::<20>::new();
        now.push(w::freq3(freq).as_bytes());
        now.push(b" MHz");
        w::field(lcd, 8, W - 16, 68, 88, 84, now.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
        let mut left = Buf::<16>::new();
        let _ = uwrite!(left, "ETA {} s", eta);
        w::field(lcd, 8, W - 16, 92, 112, 108, left.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
        return;
    }
    title(lcd, b"Birdies");
    let mut done = Buf::<24>::new();
    let _ = uwrite!(done, "Done: {} birdies found", app.prefs.birdie_n);
    w::field(lcd, 8, W - 16, 40, 58, 54, done.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
    if app.store_ro {
        w::field(lcd, 8, W - 16, 60, 78, 74, b"Not saved: bringup build", const { &w::st(&BODY, SUB, BG, Align::Left) });
    }
    if app.prefs.birdie_n == 0 {
        w::field(lcd, 8, W - 16, 88, 120, 104, "No birdies found — nothing to add".as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
        return;
    }
    let top = if app.store_ro { 84 } else { 64 };
    let vis = 6u16;
    let start = super::lookout_nav::window_start(s.sel, app.prefs.birdie_n as u16, vis);
    for row in 0..vis {
        let i = (start + row) as usize;
        if i >= app.prefs.birdie_n as usize {
            break;
        }
        let (f, rssi) = app.prefs.birdie[i];
        let y = top + row as i32 * 22;
        let mut line = Buf::<24>::new();
        line.push(w::freq3(f).as_bytes());
        let _ = uwrite!(line, " {}", rssi);
        let (fg, bg) = super::lookout_nav::pick_colors(i as u16 == s.sel);
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, line.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
    }
}

fn draw_packs(lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Label packs");
    for i in 0..7u8 {
        let y = 48 + i as i32 * 24;
        let (fg, bg) = super::lookout_nav::pick_colors(i as u16 == s.sel);
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, ferrite_core::places::pack_name(i).as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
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
        let mut mot = Buf::<36>::new();
        let mut alt = Buf::<40>::new();
        let mut spd = Buf::<40>::new();
        // GGA altitude is already mean sea level. The geoid field is not applied again.
        crate::screens::gps::alt_u(f.alt_m, app.set.units, &mut alt);
        crate::screens::gps::speed_u(f.speed_kmh, app.set.units, &mut spd);
        mot.push(b"Alt ");
        mot.push(alt.as_bytes());
        mot.push(b"  ");
        mot.push(spd.as_bytes());
        let _ = uwrite!(mot, "  {}", f.heading);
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
        let mut dist = Buf::<16>::new();
        crate::screens::gps::dist_u(metres, app.set.units, &mut dist);
        near.push(dist.as_bytes());
        let _ = uwrite!(near, " {} deg", brg);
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
    // Wrap after a comma when the next field does not fit. A field longer than the line continues on the next line.
    let cols = ((W - 16) / ferrite_ui::fonts::BODY_ADV).max(1) as usize;
    let mut y = 70;
    for row in 0..4u8 {
        let idx = app.nmea_i.wrapping_sub(1).wrapping_sub(row) as usize % 4;
        let n = app.nmea_len[idx] as usize;
        if n == 0 {
            continue;
        }
        let text = &app.nmea[idx][..n];
        let lines = nmea_lines(text, cols);
        // A sentence is drawn whole. One that would run into the footer stays off this page.
        if y + lines * 16 > w::HINT_Y {
            break;
        }
        let mut at = 0;
        while at < text.len() {
            let end = nmea_break(text, at, cols);
            let color = if row == 0 { TEXT } else { SUB };
            w::field(lcd, 8, W - 16, y, y + 16, y + 13, &text[at..end], &w::st(&BODY, color, BG, Align::Left));
            at = end;
            y += 16;
        }
        y += 4;
    }
}

/// End of the next NMEA line: after the last comma that fits, or the line width when one field is longer.
fn nmea_break(text: &[u8], at: usize, cols: usize) -> usize {
    let hard = (at + cols).min(text.len());
    if hard == text.len() {
        return hard;
    }
    if let Some(i) = text[at..hard].iter().rposition(|&c| c == b',') {
        if i + 1 < hard - at || text[at + i] == b',' {
            return at + i + 1;
        }
    }
    hard
}

fn nmea_lines(text: &[u8], cols: usize) -> i32 {
    let mut at = 0;
    let mut n = 0;
    while at < text.len() {
        at = nmea_break(text, at, cols);
        n += 1;
    }
    n.max(1)
}

/// Half-width of the map, metres, for each zoom step. Right zooms in.
const MAP_ZOOM_M: [i32; 6] = [4_000, 2_000, 1_000, 500, 250, 120];

fn draw_map(app: &App, lcd: &mut impl Panel, s: SigScan, cx: &Cx<impl ChannelStore>) {
    title(lcd, b"Map");
    let _plot = w::overlap_ok(); // the marker, track, scale and labels sit on the grid
    let top = 48;
    let bot = w::HINT_Y - 36;
    lcd.fill(8, top, W - 16, bot - top, BG);
    for i in 1..4 {
        let x = 8 + i * ((W - 16) / 4);
        lcd.fill(x, top, 1, bot - top, LINE);
        let y = top + i * ((bot - top) / 4);
        lcd.fill(8, y, W - 16, 1, LINE);
    }
    // North mark: a short stem and the letter, with a gap so they do not overlap.
    lcd.fill(W - 18, top + 6, 2, 8, TEXT);
    lcd.fill(W - 21, top + 6, 8, 2, TEXT);
    w::field(lcd, W - 28, 18, top + 18, top + 35, top + 31, b"N", const { &w::st(&BODY_B, TEXT, BG, Align::Center) });
    if !app.gps_ok {
        line(lcd, 140, b"No fix");
        return;
    }
    let zoom = s.sel.min(5) as usize;
    let half_m = MAP_ZOOM_M[zoom];
    let map_w = W - 24;
    let map_h = bot - top - 8;
    // 1e-7 degree is about 0.0111 m of latitude. Longitude shrinks with the cosine of the fix latitude.
    let cos = crate::lon_cos256(app.gps_lat);
    let plot_m = |east_m: i32, north_m: i32| -> (i32, i32) {
        let x = 12 + map_w / 2 + east_m * (map_w / 2) / half_m;
        let y = top + 4 + map_h / 2 - north_m * (map_h / 2) / half_m;
        (x.clamp(10, W - 12), y.clamp(top + 2, bot - 2))
    };
    let plot = |lat: i32, lon: i32| -> (i32, i32) {
        let north_m = (lat as i64 - app.gps_lat as i64) * 111_195 / 10_000_000;
        let east_m = (lon as i64 - app.gps_lon as i64) * 111_195 / 10_000_000 * cos as i64 / 256;
        plot_m(east_m as i32, north_m as i32)
    };
    // Major roads near the closest street center, when the fix is inside about 40 km.
    let mut street_pack = 0u8;
    let mut street_m = u32::MAX;
    for pack in 1..=5u8 {
        let Some((plat, plon)) = ferrite_core::streets::center(pack) else { continue };
        let (m, _) = ferrite_core::places::dist_bearing(app.gps_lat, app.gps_lon, plat, plon);
        if m < street_m {
            street_m = m;
            street_pack = pack;
        }
    }
    if street_m < 40_000 {
        if let Some((plat, plon)) = ferrite_core::streets::center(street_pack) {
            let inside = |x: i32, y: i32| (10..=W - 12).contains(&x) && (top + 2..=bot - 2).contains(&y);
            for road in ferrite_core::streets::roads(street_pack) {
                for wdw in road.pts.windows(2) {
                    let lat0 = plat + wdw[0].1 as i32 * 100;
                    let lon0 = plon + wdw[0].0 as i32 * 100;
                    let lat1 = plat + wdw[1].1 as i32 * 100;
                    let lon1 = plon + wdw[1].0 as i32 * 100;
                    let north0 = (lat0 as i64 - app.gps_lat as i64) * 111_195 / 10_000_000;
                    let east0 = (lon0 as i64 - app.gps_lon as i64) * 111_195 / 10_000_000 * cos as i64 / 256;
                    let north1 = (lat1 as i64 - app.gps_lat as i64) * 111_195 / 10_000_000;
                    let east1 = (lon1 as i64 - app.gps_lon as i64) * 111_195 / 10_000_000 * cos as i64 / 256;
                    let x0 = 12 + map_w / 2 + east0 as i32 * (map_w / 2) / half_m;
                    let y0 = top + 4 + map_h / 2 - north0 as i32 * (map_h / 2) / half_m;
                    let x1 = 12 + map_w / 2 + east1 as i32 * (map_w / 2) / half_m;
                    let y1 = top + 4 + map_h / 2 - north1 as i32 * (map_h / 2) / half_m;
                    if inside(x0, y0) && inside(x1, y1) {
                        stroke(lcd, x0, y0, x1, y1, LINE);
                    }
                }
            }
            w::field(lcd, 8, 40, top + 4, top + 20, top + 16, b"OSM", const { &w::st(&BODY, SUB, BG, Align::Left) });
        }
    }
    // The coarse pack outline stays on the map when the fix is inside about 40 km of that pack.
    let (near_pack, near_m, _) = ferrite_core::places::nearest_pack(app.gps_lat, app.gps_lon);
    if near_m < 40_000 {
        let pts = ferrite_core::places::outline(near_pack);
        let raw = |lat: i32, lon: i32| -> (i32, i32) {
            let north_m = (lat as i64 - app.gps_lat as i64) * 111_195 / 10_000_000;
            let east_m = (lon as i64 - app.gps_lon as i64) * 111_195 / 10_000_000 * cos as i64 / 256;
            let x = 12 + map_w / 2 + east_m as i32 * (map_w / 2) / half_m;
            let y = top + 4 + map_h / 2 - north_m as i32 * (map_h / 2) / half_m;
            (x, y)
        };
        let inside = |x: i32, y: i32| (10..=W - 12).contains(&x) && (top + 2..=bot - 2).contains(&y);
        for wdw in pts.windows(2) {
            let (x0, y0) = raw(wdw[0].0 as i32 * 100_000, wdw[0].1 as i32 * 100_000);
            let (x1, y1) = raw(wdw[1].0 as i32 * 100_000, wdw[1].1 as i32 * 100_000);
            // A segment that leaves the map stays off, so the outline is not dragged along the edge.
            if inside(x0, y0) && inside(x1, y1) {
                stroke(lcd, x0, y0, x1, y1, SUB);
            }
        }
    }
    let ntrail = app.trail_n.min(32);
    let start = app.trail_n.saturating_sub(ntrail);
    let mut prev: Option<(i32, i32)> = None;
    for k in 0..ntrail {
        let (east, north) = app.trail[(start as usize + k as usize) % 32];
        let (x, y) = plot_m(east as i32, north as i32);
        if let Some((px, py)) = prev {
            stroke(lcd, px, py, x, y, AMBER);
        }
        prev = Some((x, y));
    }
    // GPS-stamped scan and Close Call hits from the activity log.
    let mut labels: [(i32, i32); 8] = [(0, 0); 8];
    let mut label_n = 0usize;
    for i in 0..app.sigint.len().min(40) {
        let Some(hit) = app.sigint.get(i) else { break };
        if !hit.gps {
            continue;
        }
        let (x, y) = plot(hit.lat, hit.lon);
        lcd.fill(x - 2, y - 2, 4, 4, if hit.close { GREEN } else { SUB });
        // Zoomed in, a short frequency label sits beside the marker when it does not cover another label.
        if half_m <= 1_000 && label_n < labels.len() {
            let clash = labels[..label_n].iter().any(|&(lx, ly)| (lx - x).abs() < 36 && (ly - y).abs() < 12);
            if !clash && x + 40 < W - 8 && y > top + 4 {
                let mut tag = Buf::<8>::new();
                let _ = uwrite!(tag, "{}.{}", hit.freq / 1_000_000, (hit.freq / 10_000) % 100);
                w::field(lcd, x + 4, 40, y - 6, y + 8, y + 5, tag.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
                labels[label_n] = (x, y);
                label_n += 1;
            }
        }
    }
    let (x, y) = plot(app.gps_lat, app.gps_lon);
    let course = cx.store.data().fix().map(|f| f.heading).unwrap_or(0);
    crate::screens::lists::arrow(lcd, x, y, 8, course as i32, BLUE, BG);
    // Scale bar: a round distance that fits in about a third of the map.
    let bar_m = half_m;
    let bar_px = (bar_m * (map_w / 2) / half_m).clamp(8, 90);
    lcd.fill(16, bot - 12, bar_px, 3, TEXT);
    lcd.fill(16, bot - 16, 2, 8, TEXT);
    lcd.fill(16 + bar_px - 2, bot - 16, 2, 8, TEXT);
    let mut scale = Buf::<16>::new();
    crate::screens::gps::dist_u(bar_m as u32, app.set.units, &mut scale);
    w::field(lcd, 28, 72, bot - 32, bot - 16, bot - 18, scale.as_bytes(), const { &w::st(&BODY_B, TEXT, BG, Align::Left) });
    let (pack, metres, brg) = ferrite_core::places::nearest_pack(app.gps_lat, app.gps_lon);
    let mut near = Buf::<36>::new();
    let mut dist = Buf::<16>::new();
    crate::screens::gps::dist_u(metres, app.set.units, &mut dist);
    near.push(ferrite_core::places::pack_name(pack).as_bytes());
    near.push(b"  ");
    near.push(dist.as_bytes());
    if metres < 1000 {
        let _ = brg;
    } else {
        let _ = uwrite!(near, " {} deg", brg);
    }
    w::field(lcd, 8, W - 16, bot + 2, bot + 18, bot + 15, near.as_bytes(), const { &w::st(&BODY, TEXT, BG, Align::Left) });
    let mut pos = Buf::<36>::new();
    let mut lat = Buf::<16>::new();
    let mut lon = Buf::<16>::new();
    deg_text(app.gps_lat, &mut lat);
    deg_text(app.gps_lon, &mut lon);
    pos.push(lat.as_bytes());
    pos.push(b"  ");
    pos.push(lon.as_bytes());
    w::field(lcd, 8, W - 16, bot + 18, w::HINT_Y - 1, bot + 31, pos.as_bytes(), const { &w::st(&BODY, SUB, BG, Align::Left) });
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
        if lv.heard_tone != 0 {
            let known = ferrite_core::closecall::book()
                .hits
                .iter()
                .take(ferrite_core::closecall::book().n as usize)
                .any(|h| h.freq.abs_diff(s.hold) <= 500 && h.tone == lv.heard_tone);
            if !known {
                close_note(app, s.hold, s.rssi, lv.heard_tone);
            }
        }
        if app.now.wrapping_sub(app.sigint_awake) >= 1000 {
            app.sigint_awake = app.now;
            app.out.push(RadioCmd::Activity);
        }
        if app.now.wrapping_sub(s.since) >= app.prefs.cc_hold_ms as u32 {
            close_resume(app, &mut s);
            app.screen = Screen::ScanSig(s);
            return;
        }
        app.screen = Screen::ScanSig(s);
        return;
    }
    // 6 m is below the counter's 64 MHz floor, so that band uses the scan engine's fast pass.
    let six = app.prefs.cc_bands & 1 != 0;
    if let ferrite_core::msg::ModeLive::Probe { freq, rssi, tone } = live.mode {
        if freq == 0 {
            app.close_skip = 0;
        }
        if freq != 0
            && freq.abs_diff(app.close_skip) > 500
            && rssi >= app.prefs.cc_dbm
            && !app.prefs.ignored(freq)
            && crate::screens::probe::countable(freq)
        {
            s.page = 23;
            s.hold = freq;
            s.rssi = rssi;
            s.since = app.now;
            close_alert(app, freq, rssi, tone);
            if !app.unattended.on || listen_wanted(app, freq) {
                close_listen(app, slot, freq);
            }
            app.screen = Screen::ScanSig(s);
            return;
        }
    }
    if six && s.close_look {
        if lv.held && lv.freq != 0 && lv.freq.abs_diff(app.close_skip) > 500 && lv.rssi_raw >= app.prefs.cc_dbm && !app.prefs.ignored(lv.freq) {
            app.out.push(RadioCmd::Scan { slot, on: false });
            s.page = 23;
            s.hold = lv.freq;
            s.rssi = lv.rssi_raw;
            close_alert(app, lv.freq, lv.rssi_raw, 0);
            if !app.unattended.on || listen_wanted(app, lv.freq) {
                close_listen(app, slot, lv.freq);
            }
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
    if app.store_ro {
        line(lcd, 220, b"Not saved: bringup build");
    }
    let mut hold = Buf::<16>::new();
    let _ = uwrite!(hold, "Hold {} s", app.prefs.cc_hold_ms / 1000);
    line(lcd, 240, hold.as_bytes());
}

fn draw_close_set(app: &App, lcd: &mut impl Panel, s: SigScan) {
    title(lcd, b"Close Call set");
    let bands = app.prefs.cc_bands;
    let rows: [Buf<28>; 8] = [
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
        {
            let mut b = Buf::new();
            let _ = uwrite!(b, "Hold {} s", app.prefs.cc_hold_ms / 1000);
            b
        },
    ];
    for (i, row) in rows.iter().enumerate() {
        let y = 46 + i as i32 * 22;
        let (fg, bg) = super::lookout_nav::pick_colors(i as u16 == s.sel);
        w::field(lcd, 8, W - 16, y, y + 20, y + 16, row.as_bytes(), &w::st(&BODY, fg, bg, Align::Left));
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
        6 => app.prefs.cc_dnd = !app.prefs.cc_dnd,
        _ => {
            let step = 1000u16;
            let v = app.prefs.cc_hold_ms;
            app.prefs.cc_hold_ms = if up {
                (v + step).min(ferrite_core::closecall::HOLD_MAX)
            } else {
                v.saturating_sub(step).max(ferrite_core::closecall::HOLD_MIN)
            };
        }
    }
    let _ = up;
    app.prefs.dirty = true;
}
