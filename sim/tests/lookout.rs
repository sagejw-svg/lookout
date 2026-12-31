//! The activity scan keeps running when flash writes are refused, as on the bring-up image.

mod common;
use common::Radio;
use ferrite_app::chan::ChannelStore;

#[test]
fn sweep_moves_off_the_home_frequency() {
    let mut r = Radio::new();
    r.sim.app_mut().prefs.scan_wx = true;
    r.sim.jump(76);
    r.wait(200);
    let text = r.sim.screen_text();
    assert!(text.contains("162."), "{text}");
    assert!(text.contains("NOAA"), "{text}");
}

#[test]
fn side1_monitor_does_not_stop_the_sweep() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(400);
    r.press(ferrite_core::keys::Key::Side(1));
    r.wait(800);
    let screen = r.sim.app().screen();
    assert!(
        matches!(screen, ferrite_app::screens::Screen::ScanSig(s) if s.page == 0 || s.page == 1 || s.page == 4),
        "monitor left the scanner: {}",
        r.sim.screen_text()
    );
}

#[test]
fn opening_the_log_stops_the_range_scan() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(400);
    assert!(r.sim.radio().live.slots[0].scanning, "sweep started");
    r.press(ferrite_core::keys::Key::Digit(2));
    r.wait(200);
    assert!(!r.sim.radio().live.slots[0].scanning, "log page left the range scan running");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(400);
    let screen = r.sim.app().screen();
    assert!(
        matches!(screen, ferrite_app::screens::Screen::ScanSig(s) if s.page == 0 || s.page == 1 || s.page == 4),
        "sweep did not resume: {}",
        r.sim.screen_text()
    );
}

#[test]
fn survey_finds_90_3_with_the_slot_off_broadcast() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(200);
    // Leave the activity scan and open the survey with the slot still on its ham frequency.
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(4));
    r.press(ferrite_core::keys::Key::Digit(1));
    wait_scan(&mut r, 2_000);
    let live = r.sim.radio().live.mode;
    assert!(
        matches!(live, ferrite_core::msg::ModeLive::Fm { .. }),
        "survey lost the SI4732 after the lease window: {live:?}"
    );
    let ui = r.sim.readback();
    assert!(ui.contains("si4732 on=1"), "{ui}");
    wait_scan(&mut r, 20_000);
    let ui = r.sim.readback();
    assert!(ui.contains("9030") && ui.contains("THE TOWN"), "survey missed 90.3:\n{ui}");
}

/// Wait, and dismiss a sample alert so it does not cover the scanner.
fn wait_scan(r: &mut Radio, ms: u32) {
    let end = r.t + ms;
    while r.t < end {
        if r.sim.screen_name() == "Alert" {
            r.press(ferrite_core::keys::Key::Exit);
        } else {
            r.wait(20);
        }
    }
}

#[test]
fn everything_scan_includes_902_to_928() {
    let mut saw = false;
    let mut i = 0u16;
    while let Some(p) = ferrite_core::sigint::profile_point(ferrite_core::sigint::Profile::Everything, i) {
        if (ferrite_core::freq::mhz(902)..ferrite_core::freq::mhz(928)).contains(&p.freq) {
            saw = true;
            break;
        }
        i += 1;
    }
    assert!(saw, "Everything has no 902-928 point");
}

#[test]
fn close_call_does_not_toast_the_relay() {
    let mut r = Radio::new();
    r.run("menu 0 4 9 8; wait 1500ms");
    let ui = r.sim.readback();
    assert!(!ui.contains("Watch off"), "Close Call showed the relay toast:\n{ui}");
    assert!(ui.contains("scan page=21"), "{ui}");
}

#[test]
fn lora_watch_lists_the_presets_on_ui() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(0));
    for _ in 0..3 {
        r.press(ferrite_core::keys::Key::Down);
    }
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(400);
    let ui = r.sim.readback();
    assert!(ui.contains("LongFast") && ui.contains("Listening"), "{ui}");
    r.press(ferrite_core::keys::Key::Right);
    r.wait(200);
    let ui = r.sim.readback();
    assert!(ui.contains("LongTurbo"), "{ui}");
}

#[test]
fn band_bars_jump_to_the_strongest_peak() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(300);
    r.press(ferrite_core::keys::Key::Digit(5));
    r.press(ferrite_core::keys::Key::Digit(1));
    r.wait(200);
    r.sim.app_mut().sigint.clear();
    let before = r.sim.radio().live.slots[0].freq;
    r.press(ferrite_core::keys::Key::Star);
    let ui = r.sim.readback();
    assert!(ui.contains("No signal"), "{ui}");
    assert_eq!(r.sim.radio().live.slots[0].freq, before, "no signal must not retune");

    let weak = ferrite_core::freq::mhz(146) + 52_000;
    let strong = ferrite_core::freq::mhz(146) + 94_000;
    {
        let app = r.sim.app_mut();
        assert!(app.sigint.note(ferrite_core::sigint::Hit::heard(weak, 1, 0, -80, 0, [0; 8], 0)));
        assert!(app.sigint.note(ferrite_core::sigint::Hit::heard(strong, 2, 0, -70, 0, [0; 8], 0)));
        assert!(app.prefs.ignore_add(strong, ferrite_core::sigint::TAG_USER));
    }
    r.wait(40);
    let ui = r.sim.readback();
    assert!(ui.contains("peak freq=") && ui.contains(&format!("{weak}")), "{ui}");
    r.press(ferrite_core::keys::Key::Star);
    r.wait(200);
    let ui = r.sim.readback();
    assert!(ui.contains("Tuned"), "{ui}");
    assert_eq!(r.sim.radio().live.slots[0].freq, weak, "{ui}");
    assert!(!r.sim.radio().live.tx.keyed, "jump must stay in receive");
    r.press(ferrite_core::keys::Key::Ptt(ferrite_core::keys::PTT_A));
    r.wait(100);
    assert!(!r.sim.radio().live.tx.keyed, "PTT keyed after the jump");
    r.sim.key(ferrite_core::keys::Key::Ptt(ferrite_core::keys::PTT_A), false);
    let _ = r.take_cmds();
    r.press(ferrite_core::keys::Key::Exit);
    let cmds = r.take_cmds();
    assert!(
        cmds.iter().any(|c| matches!(c, ferrite_core::msg::RadioCmd::TuneSlot { freq, .. } if *freq == before)),
        "BACK did not restore the frequency: {cmds:?}"
    );
    let screen = r.sim.app().screen();
    assert!(matches!(screen, ferrite_app::screens::Screen::ScanSig(s) if s.page == 6 && s.jump_back == 0));

    {
        let app = r.sim.app_mut();
        app.prefs.ignore_clear();
        app.prefs.birdie_note(strong, -70);
    }
    r.press(ferrite_core::keys::Key::Star);
    r.wait(200);
    assert_eq!(r.sim.radio().live.slots[0].freq, weak, "birdie candidate was chosen");
}

#[test]
fn scan_wx_defaults_off_and_can_be_turned_on() {
    let mut r = Radio::new();
    assert!(!r.sim.app().prefs.scan_wx, "Scan WX starts off");
    r.sim.jump(76);
    r.wait(400);
    let text = r.sim.screen_text();
    assert!(!text.contains("162.4") && !text.contains("NOAA"), "WX scanned while Scan WX is off:\n{text}");
    let ui = r.sim.readback();
    assert!(ui.contains("scanwx on=0"), "{ui}");

    // WX stays tunable by hand while the scan skips it.
    let wx = ferrite_core::freq::mhz(162) + 40_000;
    r.press(ferrite_core::keys::Key::Exit);
    r.home();
    r.run("type 16240; press OK; wait 300ms");
    assert_eq!(r.sim.radio().live.slots[0].freq, wx, "manual WX tune failed");

    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(6));
    r.wait(100);
    for _ in 0..3 {
        r.press(ferrite_core::keys::Key::Down);
    }
    let text = r.sim.screen_text();
    assert!(text.contains("Scan WX") && text.contains("Off"), "{text}");
    r.press(ferrite_core::keys::Key::Right);
    r.wait(80);
    assert!(r.sim.app().prefs.scan_wx, "scan settings did not turn Scan WX on");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(500);
    let text = r.sim.screen_text();
    assert!(text.contains("162.") || text.contains("NOAA"), "Scan WX on did not visit weather:\n{text}");

    // The same toggle is on Tools > Unattended.
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(100);
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("Scan WX"), "{text}");
    r.press(ferrite_core::keys::Key::Down);
    r.press(ferrite_core::keys::Key::Right);
    r.wait(80);
    assert!(!r.sim.app().prefs.scan_wx, "Unattended settings did not turn Scan WX off");

    // Band bars and jump ignore a WX peak while Scan WX is off.
    r.press(ferrite_core::keys::Key::Exit);
    r.press(ferrite_core::keys::Key::Exit);
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(5));
    r.press(ferrite_core::keys::Key::Digit(1));
    r.wait(80);
    {
        let app = r.sim.app_mut();
        app.sigint.clear();
        assert!(app.sigint.note(ferrite_core::sigint::Hit::heard(wx, 1, 0, -60, 0, [0; 8], 0)));
        assert!(app.sigint.note(ferrite_core::sigint::Hit::heard(
            ferrite_core::freq::mhz(146) + 52_000,
            2,
            0,
            -80,
            0,
            [0; 8],
            0
        )));
    }
    let text = r.sim.screen_text();
    assert!(!text.contains("NOAA"), "band bars showed NOAA while Scan WX is off:\n{text}");
    r.press(ferrite_core::keys::Key::Star);
    r.wait(200);
    assert_eq!(
        r.sim.radio().live.slots[0].freq,
        ferrite_core::freq::mhz(146) + 52_000,
        "jump chose WX while Scan WX is off"
    );
}

#[test]
fn listen_on_hit_opens_the_slot_and_hangs() {
    let mut r = Radio::new();
    assert!(r.sim.app().prefs.listen_hit, "Listen on hit starts on");
    assert_eq!(r.sim.app().prefs.listen_hang_ms, 3_000);
    r.sim.radio_mut().carrier_on = 1;
    r.sim.jump(76);
    let mut heard = false;
    for _ in 0..40 {
        r.wait(100);
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 1) {
            heard = r.sim.radio().live.slots[0].squelch_open;
            break;
        }
    }
    assert!(heard, "analog hit did not open the slot squelch:\n{}", r.sim.readback());
    r.wait(200);
    let ui = r.sim.readback();
    assert!(ui.contains("listen on=1 hang=3000 heard=1"), "{ui}");
    let made = ui
        .lines()
        .find(|l| l.starts_with("listen "))
        .and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix("made=")))
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(0);
    assert!(made > 0, "listen hit left audio made=0:\n{ui}");
    assert!(ui.contains("audio made="), "ui audio line missing after the hit:\n{ui}");
    r.wait(2_000);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 1 || s.page == 4),
        "listen did not stay on the hit:\n{}",
        r.sim.screen_text()
    );

    r.sim.radio_mut().carrier_on = 0;
    r.sim.radio_mut().quiet = true;
    r.wait(3_200);
    // Hang is 3 s, then tone search may run. The sweep is back after both.
    r.wait(3_500);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 0),
        "scan did not resume after the hang:\n{}",
        r.sim.screen_text()
    );

    // A dark overnight screen stays quiet unless Listen dark is on.
    r.sim.app_mut().prefs.listen_dark = false;
    r.sim.app_mut().v5.dark = true;
    r.sim.radio_mut().quiet = false;
    r.sim.radio_mut().carrier_on = 1;
    let mut dark_hit = false;
    for _ in 0..40 {
        r.wait(100);
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 1) {
            dark_hit = true;
            break;
        }
    }
    assert!(dark_hit, "dark scan did not stop on the carrier");
    let ui = r.sim.readback();
    assert!(ui.contains("heard=0") && ui.contains("dark=1"), "{ui}");
}

#[test]
fn continue_and_session_skip_resume_a_hit() {
    let mut r = Radio::new();
    r.sim.radio_mut().carrier_on = 1;
    r.sim.jump(76);
    let mut hold = 0;
    for _ in 0..40 {
        r.wait(100);
        if let ferrite_app::screens::Screen::ScanSig(s) = r.sim.app().screen() {
            if s.page == 1 {
                hold = s.hold;
                break;
            }
        }
    }
    assert_ne!(hold, 0, "scan did not stop on the carrier");
    let ui = r.sim.readback();
    assert!(ui.contains("\"Cont\"") && ui.contains("\"Skip\"") && ui.contains("\"Exit\""), "{ui}");

    r.press(ferrite_core::keys::Key::Digit(1));
    r.wait(80);
    assert!(
        !matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 1 && s.hold == hold),
        "continue stayed on the hit:\n{}",
        r.sim.screen_text()
    );

    // Wait for the next hit, then skip this frequency for the session.
    let mut again = 0;
    for _ in 0..40 {
        r.wait(100);
        if let ferrite_app::screens::Screen::ScanSig(s) = r.sim.app().screen() {
            if s.page == 1 {
                again = s.hold;
                break;
            }
        }
    }
    assert_ne!(again, 0, "scan did not stop again");
    r.press(ferrite_core::keys::Key::Digit(6));
    r.wait(150);
    let ui = r.sim.readback();
    assert!(ui.contains("sess n=1"), "{ui}");
    r.sim.radio_mut().carrier_on = 1;
    for _ in 0..20 {
        r.wait(100);
        if let ferrite_app::screens::Screen::ScanSig(s) = r.sim.app().screen() {
            if s.page == 1 {
                assert_ne!(s.hold, again, "session skip stopped on the same frequency");
            }
        }
    }

    // Pause, then key 1 continues.
    r.sim.radio_mut().carrier_on = 0;
    r.sim.radio_mut().quiet = true;
    for _ in 0..40 {
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 0) {
            break;
        }
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 1 || s.page == 4) {
            r.press(ferrite_core::keys::Key::Digit(1));
        }
        r.wait(100);
    }
    r.press(ferrite_core::keys::Key::Digit(1));
    r.wait(100);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.paused),
        "pause did not stick"
    );
    let ui = r.sim.readback();
    assert!(ui.contains("\"Cont\""), "{ui}");
    r.press(ferrite_core::keys::Key::Digit(1));
    r.wait(200);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if !s.paused),
        "continue did not resume the paused scan"
    );
}

#[test]
fn refused_flash_writes_do_not_stop_the_scanner() {
    let mut r = Radio::new();
    r.home();
    r.sim.refuse_flash();
    r.run("menu 0 4 9 1; wait 2s");
    let screen = r.sim.app().screen();
    assert!(
        matches!(screen, ferrite_app::screens::Screen::ScanSig(s) if s.page == 0 || s.page == 1 || s.page == 4),
        "scanner left the scan screen"
    );
    // A refused prefs or log write must not panic the simulator, and the scan screen stays up.
    r.run("wait 2s");
    assert!(matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(_)));
}

/// Lookout live events must not slow the activity scan. The sweep moves the tuned frequency;
/// the subscribed run keeps at least 90% of the unsubscribed frequency changes over four seconds.
#[test]
fn lookout_live_stream_does_not_slow_the_scan() {
    let plain = scan_steps(false);
    let streamed = scan_steps(true);
    std::println!("scan frequency changes in 4 s: plain {plain}, with Lookout live {streamed}");
    assert!(plain > 2, "the scan moved: {plain}");
    assert!(streamed * 10 >= plain * 9, "live stream slowed the scan: {streamed} vs {plain}");
}

fn scan_steps(stream: bool) -> u32 {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(200);
    // NOAA holds the sweep and can raise a weather alert. Measure only after the sweep has left that channel.
    let ready = r.t + 30000;
    while r.t < ready {
        if r.sim.screen_name() == "Alert" {
            r.press(ferrite_core::keys::Key::Exit);
            continue;
        }
        if r.sim.screen_name() == "Scan" && scan_freq(&mut r) != "162.400" && !scan_freq(&mut r).is_empty() {
            break;
        }
        r.wait(20);
    }
    if stream {
        feed_link(&mut r, 1, ferrite_core::link::msg::HELLO, &[ferrite_core::link::PROTOCOL, 0, 0, 0, 0, 0, 0, 0, 0, b'l', b'v']);
        feed_link(&mut r, 2, ferrite_core::link::msg::SUBSCRIBE, &[0, 0, ferrite_core::link::event::LOOKOUT]);
    }
    let mut steps = 0u32;
    let mut last = scan_freq(&mut r);
    let end = r.t + 4000;
    let mut seq = 3u8;
    while r.t < end {
        if r.sim.screen_name() == "Alert" {
            r.press(ferrite_core::keys::Key::Exit);
            r.wait(40);
            continue;
        }
        if r.sim.screen_name() != "Scan" {
            break;
        }
        if stream {
            // Keep the subscription alive and drain the cable so the event budget can send.
            let _ = r.sim.term_take();
            if r.t % 400 < 20 {
                seq = seq.wrapping_add(1);
                let mut w = [0u8; ferrite_core::link::MAX_WIRE];
                let n = ferrite_core::link::build(
                    ferrite_core::link::msg::SUBSCRIBE,
                    seq,
                    &[0, 0, ferrite_core::link::event::LOOKOUT | ferrite_core::link::event::RENEW],
                    &mut w,
                )
                .unwrap();
                r.sim.term_feed(&w[..n]);
            }
        }
        r.wait(20);
        let freq = scan_freq(&mut r);
        if freq != last && !freq.is_empty() {
            steps += 1;
            last = freq;
        }
    }
    steps
}

fn scan_freq(r: &mut Radio) -> String {
    r.sim.screen_text()
        .lines()
        .find(|l| l.chars().next().is_some_and(|c| c.is_ascii_digit()) && l.contains('.'))
        .unwrap_or("")
        .to_string()
}

#[test]
fn birdie_search_shows_progress_and_keeps_the_result() {
    let mut r = Radio::new();
    r.run("menu 0 4 9 3");
    r.wait(200);
    let prompt = r.sim.screen_text();
    assert!(prompt.contains("Remove antenna"), "{prompt}");
    assert!(prompt.contains("OK to start"), "{prompt}");
    assert!(prompt.contains("Both sweeps"), "{prompt}");
    let ui = r.sim.readback();
    assert!(ui.contains("birdie page=12"), "{ui}");

    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    let sweep = r.sim.screen_text();
    assert!(sweep.contains("Sweep 1 of 2"), "{sweep}");
    assert!(sweep.contains('%'), "{sweep}");
    assert!(sweep.contains("MHz"), "{sweep}");
    assert!(sweep.contains("ETA"), "{sweep}");
    let ui = r.sim.readback();
    assert!(ui.contains("birdie page=13"), "{ui}");
    assert!(ui.contains("eta="), "{ui}");

    r.press(ferrite_core::keys::Key::Exit);
    r.wait(100);
    let ask = r.sim.screen_text();
    assert!(ask.contains("Stop search?"), "{ask}");
    assert!(ask.contains("OK=stop"), "{ask}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(100);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 13),
        "BACK did not keep the sweep: {}",
        r.sim.screen_text()
    );

    let end = r.t + 400_000;
    while r.t < end {
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 14) {
            break;
        }
        r.wait(40);
    }
    let done = r.sim.screen_text();
    assert!(done.contains("Done:"), "{done}");
    assert!(r.sim.app().prefs.birdie_n >= 1, "sim birdies were not found:\n{done}");
    assert!(done.contains("145.000") || done.contains("440.000"), "{done}");
    let ui = r.sim.readback();
    assert!(ui.contains("birdie page=14"), "{ui}");
    assert!(ui.contains("found="), "{ui}");
    assert!(ui.contains("14500000") || ui.contains("44000000"), "{ui}");

    r.press(ferrite_core::keys::Key::Digit(7));
    r.wait(80);
    assert!(r.sim.app().prefs.ignore_n >= 1, "add all left the ignore list empty");

    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.run("menu 0 4 9 3");
    r.wait(200);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 14),
        "last birdie results were not shown again: {}",
        r.sim.screen_text()
    );

    let mut ro = Radio::new();
    ro.sim.refuse_flash();
    ro.run("menu 0 4 9 3");
    ro.wait(200);
    let bringup = ro.sim.screen_text();
    assert!(bringup.contains("Not saved: bringup build"), "{bringup}");
}

#[test]
fn close_call_saves_listens_and_ignores() {
    ferrite_core::closecall::load(ferrite_core::closecall::Book::new());
    let mut r = Radio::new();
    r.sim.app_mut().prefs.cc_hold_ms = 2_000;
    r.sim.app_mut().prefs.cc_bands = 0b1110;
    r.run("menu 0 4 9 8");
    let end = r.t + 8_000;
    while r.t < end {
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23) {
            break;
        }
        r.wait(40);
    }
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23),
        "Close Call did not lock: {}",
        r.sim.screen_text()
    );
    assert!(ferrite_core::closecall::book().n >= 1, "hit was not saved");
    let ui = r.sim.readback();
    assert!(ui.contains("close page=23"), "{ui}");
    assert!(ui.contains("hints") && ui.contains("Save") && ui.contains("Ignore"), "{ui}");
    let freq = match r.sim.app().screen() {
        ferrite_app::screens::Screen::ScanSig(s) => s.hold,
        _ => 0,
    };
    r.press(ferrite_core::keys::Key::Up);
    r.wait(80);
    assert!(r.sim.app().prefs.ignored(freq), "UP did not ignore the hit");
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 21),
        "ignore did not continue Close Call: {}",
        r.sim.screen_text()
    );

    let mut save = Radio::new();
    let before = save.sim.store().count();
    save.sim.app_mut().prefs.cc_hold_ms = 2_000;
    save.sim.app_mut().prefs.cc_bands = 0b1110;
    save.run("menu 0 4 9 8");
    let end = save.t + 8_000;
    while save.t < end {
        if matches!(save.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23) {
            break;
        }
        save.wait(40);
    }
    save.press(ferrite_core::keys::Key::Menu);
    save.wait(120);
    assert!(save.sim.store().count() > before, "top-left did not save a channel");

    let mut hold = Radio::new();
    hold.sim.app_mut().prefs.cc_hold_ms = 2_000;
    hold.sim.app_mut().prefs.cc_bands = 0b1110;
    hold.run("menu 0 4 9 8");
    let end = hold.t + 8_000;
    while hold.t < end {
        if matches!(hold.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23) {
            break;
        }
        hold.wait(40);
    }
    let held = match hold.sim.app().screen() {
        ferrite_app::screens::Screen::ScanSig(s) => s.hold,
        _ => 0,
    };
    hold.wait(2_200);
    assert!(
        !matches!(hold.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23 && s.hold == held),
        "hold did not continue Close Call: {}",
        hold.sim.screen_text()
    );

    let mut ro = Radio::new();
    ro.sim.refuse_flash();
    ro.sim.app_mut().prefs.cc_hold_ms = 2_000;
    ro.sim.app_mut().prefs.cc_bands = 0b1110;
    ro.run("menu 0 4 9 8");
    let end = ro.t + 8_000;
    while ro.t < end {
        if matches!(ro.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23) {
            break;
        }
        ro.wait(40);
    }
    let text = ro.sim.screen_text();
    assert!(text.contains("Not saved: bringup build"), "{text}");
}

#[test]
fn lookout_softkeys_sit_over_menu_up_and_back() {
    let mut home = Radio::new();
    let before = home.sim.radio().live.slots[0].freq;
    home.press(ferrite_core::keys::Key::Up);
    home.wait(200);
    assert_ne!(home.sim.radio().live.slots[0].freq, before, "UP on home no longer tunes");

    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(300);
    let text = r.sim.screen_text();
    assert!(text.contains("OK Pause") && text.contains("UP Skip") && text.contains("BACK Exit"), "{text}");
    let ui = r.sim.readback();
    assert!(ui.contains("hints") && ui.contains("\"Pause\"") && ui.contains("\"Skip\"") && ui.contains("\"Exit\""), "{ui}");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(80);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.paused),
        "top-left did not pause: {}",
        r.sim.screen_text()
    );
    let text = r.sim.screen_text();
    assert!(text.contains("OK Cont"), "{text}");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Up);
    r.wait(80);
    let ui = r.sim.readback();
    assert!(ui.contains("Skipped") || ui.contains("sess n="), "{ui}");

    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(3200);
    let text = r.sim.screen_text();
    assert!(text.contains("OK Peak") && text.contains("UP Next") && text.contains("BACK Back"), "{text}");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(80);
    let ui = r.sim.readback();
    assert!(ui.contains("No signal") || ui.contains("Tuned") || ui.contains("jump="), "{ui}");

    let mut close = Radio::new();
    close.run("menu 0 4 9 8");
    close.wait(200);
    let text = close.sim.screen_text();
    assert!(text.contains("OK List") && text.contains("UP Set") && text.contains("BACK Back"), "{text}");
    close.press(ferrite_core::keys::Key::Menu);
    close.wait(80);
    assert!(
        matches!(close.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 42),
        "top-left did not open the Close Call list: {}",
        close.sim.screen_text()
    );

    let mut tools = Radio::new();
    tools.sim.jump(76);
    tools.press(ferrite_core::keys::Key::Digit(8));
    tools.wait(80);
    let text = tools.sim.screen_text();
    assert!(text.contains("OK Open") && text.contains("BACK Home"), "{text}");
    assert!(!text.contains("UP Next"), "launcher still says UP Next: {text}");
    tools.press(ferrite_core::keys::Key::Digit(5));
    tools.wait(80);
    assert!(
        matches!(tools.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 27),
        "launcher did not open triangulate: {}",
        tools.sim.screen_text()
    );
}

#[test]
fn unattended_watch_runs_dark_and_long_back_shows_the_summary() {
    let mut r = Radio::new();
    assert!(r.sim.app().prefs.unattended_boot, "personal build starts unattended on power-up");
    assert!(!r.sim.app().prefs.scan_wx, "Scan WX stays off");
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("Start") && text.contains("Power-up"), "{text}");
    assert!(text.contains("OK Start"), "{text}");
    r.sim.app_mut().prefs.unattended_dwell_s = 5;
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    assert!(r.sim.app().unattended.on, "Start did not begin the watch");
    assert!(!r.sim.app().v5.dark, "unattended watch blanked the screen");
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("Hits") && text.contains("Pass"), "{text}");
    let ui = r.sim.readback();
    assert!(ui.contains("unattended on=1"), "{ui}");
    r.sim.radio_mut().carrier_on = 1;
    r.wait(800);
    r.hold(ferrite_core::keys::Key::Exit);
    r.wait(120);
    assert!(
        !r.sim.app().unattended.on,
        "long BACK did not end the watch: {}",
        r.sim.screen_text()
    );
    let text = r.sim.screen_text();
    assert!(text.contains("summary") || text.contains("Hits"), "{text}");
    assert!(text.contains("BACK Exit"), "summary BACK is not labeled Exit: {text}");
    assert!(text.contains("OK Listen"), "summary OK is not labeled Listen: {text}");
    assert!(!text.contains("OK starts again"), "summary still offers a silent restart: {text}");
    assert!(
        !r.sim.cmds.iter().any(|c| matches!(c, ferrite_core::msg::RadioCmd::Transmit { on: true, .. })),
        "unattended watch keyed the transmitter"
    );

    // Countdown is armed only after restore, and any key cancels it.
    let mut boot = Radio::new();
    ferrite_app::screens::unattended::arm_countdown(boot.sim.app_mut());
    boot.wait(40);
    let text = boot.sim.screen_text();
    assert!(text.contains("Starting in") && text.contains("Any key cancels"), "{text}");
    boot.press(ferrite_core::keys::Key::Exit);
    boot.wait(80);
    assert!(!boot.sim.app().unattended.on);
    assert_eq!(boot.sim.app().unattended.count, 0);
    let text = boot.sim.screen_text();
    assert!(!text.contains("Starting in"), "countdown stayed up after a key: {text}");
}

fn start_dark_watch(r: &mut Radio, listen_dark: bool) {
    r.sim.app_mut().prefs.listen_dark = listen_dark;
    r.sim.app_mut().prefs.unattended_screen = false;
    r.sim.app_mut().prefs.unattended_dwell_s = 5;
    // The simulator's 6 m look does not finish, so Close Call goes straight to the counter.
    r.sim.app_mut().prefs.cc_bands = 0b1110;
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(80);
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    assert!(r.sim.app().unattended.on && r.sim.app().v5.dark, "watch did not start dark");
}

fn wait_step(r: &mut Radio, step: u8) -> bool {
    for _ in 0..200 {
        if r.sim.app().unattended.step == step {
            return true;
        }
        r.wait(200);
    }
    false
}

fn ham_tune_since(r: &Radio, from: usize) -> bool {
    r.sim.cmds[from..].iter().any(|c| {
        matches!(c, ferrite_core::msg::RadioCmd::TuneSlot { freq, .. } if *freq >= ferrite_core::freq::mhz(144) && *freq < ferrite_core::freq::mhz(148))
    })
}

#[test]
fn dark_watch_keeps_broadcast_and_close_call_quiet() {
    assert!(!ferrite_core::sigint::Prefs::default().listen_dark, "fresh settings turn Listen dark off");
    assert!(ferrite_core::sigint::Prefs::default().unattended_screen, "fresh settings keep the unattended screen lit");

    // Listen dark off: Close Call may lock a ham carrier, and it must not retune the speaker path.
    let mut r = Radio::new();
    assert!(r.sim.app().prefs.unattended_boot, "personal build starts the watch on power-up");
    start_dark_watch(&mut r, false);
    assert!(wait_step(&mut r, 1), "Close Call step did not start");
    let close_from = r.sim.cmds.len();
    let mut locked = false;
    for _ in 0..200 {
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23) {
            locked = true;
            break;
        }
        r.wait(200);
    }
    assert!(locked, "Close Call did not lock a carrier");
    r.wait(400);
    assert!(!ham_tune_since(&r, close_from), "dark Close Call retuned a ham hit with Listen dark off: {:?}", &r.sim.cmds[close_from..]);

    // Listen dark on: the same ham Close Call hit may open the speaker. FM broadcast still may not.
    let mut r = Radio::new();
    start_dark_watch(&mut r, true);
    assert!(wait_step(&mut r, 1), "Close Call step did not start with Listen dark on");
    let close_from = r.sim.cmds.len();
    let mut locked = false;
    for _ in 0..200 {
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 23) {
            locked = true;
            break;
        }
        r.wait(200);
    }
    assert!(locked, "Close Call did not lock a carrier with Listen dark on");
    r.wait(400);
    assert!(ham_tune_since(&r, close_from), "Listen dark on did not listen to a ham Close Call hit: {:?}", &r.sim.cmds[close_from..]);
    assert!(!ferrite_app::screens::sigint::listen_wanted(r.sim.app(), ferrite_core::freq::mhz(98) + 10_000));
    assert!(ferrite_app::screens::sigint::listen_wanted(r.sim.app(), ferrite_core::freq::mhz(146) + 52_000));
    assert!(ferrite_app::screens::sigint::listen_wanted(r.sim.app(), ferrite_core::freq::mhz(156) + 80_000));
    assert!(ferrite_app::screens::sigint::listen_wanted(r.sim.app(), ferrite_core::freq::mhz(121) + 50_000));

    // A quiet band lets the rotation reach the RDS survey. The SI4732 tunes and stays muted.
    let mut r = Radio::new();
    r.sim.radio_mut().quiet = true;
    start_dark_watch(&mut r, true);
    assert!(wait_step(&mut r, 6), "RDS survey step did not start");
    r.wait(800);
    assert!(
        r.sim.cmds.iter().any(|c| matches!(c, ferrite_core::msg::RadioCmd::SiQuiet(true))),
        "survey did not hold the SI4732 muted: {:?}",
        r.sim.cmds
    );
    assert!(
        r.sim.cmds.iter().any(|c| matches!(c, ferrite_core::msg::RadioCmd::Broadcast(ferrite_core::msg::BroadcastCmd::Fm(_)))),
        "survey did not tune FM: {:?}",
        r.sim.cmds
    );
    assert!(!r.sim.radio().live.bcast_heard, "RDS survey opened broadcast audio during the dark watch");
    // The next step powers the SI4732 down. The speaker stays shut across the handoff.
    assert!(wait_step(&mut r, 7), "survey handoff did not reach the ham step");
    r.wait(400);
    assert!(
        r.sim.cmds.iter().any(|c| matches!(c, ferrite_core::msg::RadioCmd::Broadcast(ferrite_core::msg::BroadcastCmd::Off))),
        "handoff did not turn the SI4732 off"
    );
    assert!(!r.sim.radio().live.bcast_heard, "step handoff opened broadcast audio");
}

#[test]
fn unattended_screen_on_stays_lit_and_hold_back_exits() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(80);
    let settings = r.sim.screen_text();
    assert!(settings.contains("Listen dark") && settings.contains("Off"), "{settings}");
    assert!(!r.sim.app().prefs.listen_dark, "Listen dark did not start Off");
    for _ in 0..7 {
        r.press(ferrite_core::keys::Key::Down);
    }
    r.wait(40);
    let settings = r.sim.screen_text();
    assert!(settings.contains("Screen dark"), "{settings}");
    for _ in 0..7 {
        r.press(ferrite_core::keys::Key::Up);
    }
    r.wait(40);
    r.sim.app_mut().prefs.unattended_dwell_s = 5;
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    assert!(r.sim.app().unattended.on, "Start did not begin the watch");
    assert!(!r.sim.app().v5.dark, "the default watch blanked the screen");
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("OK Pause"), "{text}");
    assert!(text.contains("Hits") && text.contains("Alerts") && text.contains("Pass"), "{text}");
    assert!(text.contains("GPS") && text.contains("Batt"), "{text}");
    r.sim.app_mut().backlight_out();
    r.wait(40);
    assert!(!r.sim.app().dark(), "backlight timeout blanked the lit watch");
    assert_eq!(r.sim.app().backlight_duty(), ferrite_app::lights::DIM_DUTY, "Dim did not lower the backlight");
    // A tap wakes the summary. BACK on that screen is Exit.
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(text.contains("BACK Exit"), "a tap did not wake the summary: {text}");
    assert!(text.contains("OK Listen"), "summary OK is not labeled Listen: {text}");
    assert!(r.sim.app().unattended.on, "a tap ended the watch");
    r.press(ferrite_core::keys::Key::Digit(1));
    r.wait(80);
    assert!(r.sim.app().unattended.on, "key 1 restarted the watch without a confirm");
    assert!(r.sim.app().unattended.restart_ask, "key 1 did not ask to restart");
    let text = r.sim.screen_text();
    assert!(text.contains("Restart the watch?") && text.contains("BACK Exit"), "{text}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    assert!(!r.sim.app().unattended.on, "BACK on the restart prompt did not exit: {}", r.sim.screen_text());
    // Start the lit watch again so the rest of the test can hold BACK.
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    assert!(r.sim.app().unattended.on, "Start did not begin the lit watch again");
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(80);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    assert!(!r.sim.app().unattended.on, "summary BACK did not end the watch: {}", r.sim.screen_text());

    // Start again and hold BACK from the lit screen.
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    assert!(r.sim.app().unattended.on, "Start did not begin the lit watch again");
    assert!(!r.sim.app().v5.dark, "the default watch blanked the screen");
    r.hold(ferrite_core::keys::Key::Exit);
    r.wait(120);
    assert!(!r.sim.app().unattended.on, "hold BACK did not end the lit watch: {}", r.sim.screen_text());
    let text = r.sim.screen_text();
    assert!(text.contains("BACK Exit") || text.contains("Exit"), "{text}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    assert!(!r.sim.app().unattended.on);
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("Start"), "summary BACK did not leave: {text}");
}

#[test]
fn boot_animation_matches_a_full_paint_without_clearing_the_header() {
    use ferrite_ui::boot::{BootInfo, Check, State};
    let checks = [Check { label: "MCU", value: "AT32F403A", state: State::Ok }];
    let info = BootInfo { version: "v0.9.21", callsign: Some(b"NOCALL"), line: None, owner: None, checks: &checks, note: None };
    let build = ferrite_ui::lookout_boot::build_line(false, false);
    let mut stepped = ferrite_ui::fb::FrameBuffer::new();
    ferrite_ui::lookout_boot::draw(&mut stepped, &info, 0, build.as_bytes());
    let header: Vec<u16> = (0..110).flat_map(|y| (0..ferrite_ui::panel::W).map(move |x| (x, y))).map(|(x, y)| stepped.at(x, y)).collect();
    let mut prev = 0;
    for t in (33..=240).step_by(33) {
        ferrite_ui::lookout_boot::advance(&mut stepped, &info, prev, t);
        prev = t;
    }
    let header_after: Vec<u16> = (0..110).flat_map(|y| (0..ferrite_ui::panel::W).map(move |x| (x, y))).map(|(x, y)| stepped.at(x, y)).collect();
    assert_eq!(header, header_after, "boot animation redrew the header");
    let mut full = ferrite_ui::fb::FrameBuffer::new();
    ferrite_ui::lookout_boot::draw(&mut full, &info, prev, build.as_bytes());
    for y in 0..ferrite_ui::panel::H {
        for x in 0..ferrite_ui::panel::W {
            assert_eq!(stepped.at(x, y), full.at(x, y), "boot frame {prev} differs at {x},{y}");
        }
    }
    let top = ferrite_ui::panel::H - 36;
    let mut colors = std::collections::BTreeSet::new();
    for y in top..top + 28 {
        for x in 0..ferrite_ui::panel::W {
            assert_ne!(full.writes[(y * ferrite_ui::panel::W + x) as usize], 0, "waterfall pixel {x},{y} was not written");
            colors.insert(full.at(x, y));
        }
    }
    assert!(colors.len() >= 2, "waterfall strip is a flat fill: {colors:?}");
}

#[test]
fn unattended_summary_lists_real_hits_and_confirms_restart() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(80);
    r.sim.app_mut().prefs.unattended_dwell_s = 5;
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    assert!(r.sim.app().unattended.on, "Start did not begin the watch");
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(80);
    {
        let run = &mut r.sim.app_mut().unattended;
        run.top_f = [
            ferrite_core::freq::mhz(145) + 18_500,
            ferrite_core::freq::mhz(108),
            ferrite_core::freq::mhz(156) + 50_000,
            ferrite_core::freq::mhz(50),
            ferrite_core::freq::mhz(162) + 40_000,
            ferrite_core::freq::mhz(462) + 56_250,
        ];
        run.top_s = [21, 11, 133, 0, 8, 5];
        run.top_r = [-60, -50, -55, -40, -70, -65];
    }
    r.wait(40);
    let text = r.sim.screen_text();
    assert!(text.contains("145.185") && text.contains("21s"), "{text}");
    assert!(text.contains("156.500") && text.contains("133s"), "{text}");
    assert!(text.contains("x1"), "summary did not show the hit count: {text}");
    assert!(text.contains("By count") || text.contains("count"), "summary did not show the count sort: {text}");
    assert!(text.contains("162.400") && text.contains("462.562"), "four real hits did not fit: {text}");
    assert!(text.contains("Marine VHF"), "summary did not use the band label: {text}");
    assert!(text.contains("2m rpt out") || text.contains("Ham 2m"), "summary did not use the 2 m label: {text}");
    assert!(!text.contains("108.000") && !text.contains("108.0 "), "band edge 108.0 stayed on the summary: {text}");
    assert!(!text.contains("50.000") && !text.contains("50.0 "), "band edge 50.0 stayed on the summary: {text}");
    assert!(!text.contains("146.520"), "a 0 s hit stayed on the summary: {text}");
    assert!(text.contains("BACK Exit"), "the hit list covered Exit: {text}");
    assert!(!text.contains("Signal"), "summary still used the generic Signal label: {text}");
    assert!(text.contains("OK Listen") && text.contains("BACK Exit"), "{text}");
    r.press(ferrite_core::keys::Key::Right);
    r.wait(40);
    let text = r.sim.screen_text();
    assert!(text.contains("By time") || text.contains("time"), "Right did not sort the summary by time: {text}");
    r.press(ferrite_core::keys::Key::Digit(1));
    r.wait(80);
    assert!(r.sim.app().unattended.on && r.sim.app().unattended.restart_ask, "key 1 restarted without asking");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    assert!(r.sim.app().unattended.on, "confirmed restart did not start the watch");
    assert!(!r.sim.app().unattended.restart_ask);
    assert!(!r.sim.app().v5.dark, "restart blanked the watch");
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("Pass"), "restart did not return to the live watch: {text}");
    r.hold(ferrite_core::keys::Key::Exit);
    r.wait(120);
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended summary") && text.contains("BACK Exit"), "restart did not leave a way back to the summary: {text}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    // After the summary is up again, OK tunes the selected station and opens the receiver.
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(40);
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(40);
    let before = r.sim.screen_text();
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(80);
    assert!(!r.sim.app().unattended.on, "OK on a heard station left the watch running");
    let f = r.sim.app().tuned_freq(r.sim.app().active());
    let shown = format!("{}.{:03}", f / 100_000, (f / 100) % 1000);
    assert!(before.contains(&shown), "OK did not tune the selected station {shown}: {before}");
}

#[test]
fn trainer_choices_are_distinct() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(0));
    r.wait(40);
    // More tools: Morse trainer is the ninth row.
    for _ in 0..8 {
        r.press(ferrite_core::keys::Key::Down);
    }
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(text.contains("Which letter"), "{text}");
    let mut seen = [0u8; 4];
    let mut n = 0usize;
    for line in text.lines() {
        let b = line.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_digit() && b[1] == b' ' && n < 4 {
            seen[n] = b[2];
            n += 1;
        }
    }
    assert_eq!(n, 4, "trainer did not show four choices: {text}");
    for i in 0..4 {
        for j in i + 1..4 {
            assert_ne!(seen[i], seen[j], "trainer choices repeat: {text}");
        }
    }
}

#[test]
fn menu_activity_submenu_back_returns_to_the_activity_menu() {
    let mut r = Radio::new();
    r.run("menu 0 4 9 4");
    r.wait(120);
    let text = r.sim.screen_text();
    assert!(!text.contains("Sweeping"), "settings opened the scan: {text}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(120);
    let text = r.sim.screen_text();
    assert!(text.contains("Activity") || text.contains("Scan"), "BACK left the Activity menu: {text}");
    assert!(
        !matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 0),
        "BACK landed on the running scan: {text}"
    );
    for path in ["menu 0 4 9 7", "menu 0 4 9 9", "menu 0 4 9 3"] {
        let mut sub = Radio::new();
        sub.run(path);
        sub.wait(80);
        sub.press(ferrite_core::keys::Key::Exit);
        sub.wait(120);
        let text = sub.sim.screen_text();
        assert!(
            !matches!(sub.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 0),
            "{path} BACK landed on the running scan: {text}"
        );
        assert!(text.contains("Activity") || text.contains("GPS") || text.contains("Close"), "{path} BACK left the Activity menu: {text}");
    }
}

#[test]
fn survey_ok_starts_when_no_station_is_selected() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(4));
    r.wait(80);
    r.sim.app_mut().v5.station_n = 1;
    r.sim.app_mut().v5.stations[0].freq = 8910;
    r.sim.app_mut().v5.survey_pick = false;
    let text = r.sim.screen_text();
    assert!(text.contains("OK Start") || text.contains("OK start"), "{text}");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(80);
    assert!(r.sim.app().v5.survey_on, "OK opened a station instead of starting: {}", r.sim.screen_text());
}

#[test]
fn survey_reaches_the_top_of_the_band_from_a_ham_slot() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(200);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(4));
    r.press(ferrite_core::keys::Key::Digit(1));
    let mut done = false;
    for _ in 0..900 {
        wait_scan(&mut r, 200);
        if !r.sim.app().v5.survey_on && r.sim.app().v5.survey_khz > 10_790 {
            done = true;
            break;
        }
    }
    assert!(done, "survey stopped at {} with {} stations", r.sim.app().v5.survey_khz, r.sim.app().v5.station_n);
    let text = r.sim.screen_text();
    assert!(text.contains("Done"), "{text}");
}

#[test]
fn home_back_opens_the_launcher_and_back_returns() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(text.contains("Lookout") && text.contains("Spectrum"), "{text}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    assert_eq!(r.sim.screen_name(), "Home", "{}", r.sim.screen_text());
}

#[test]
fn ui_shows_the_boot_line_and_every_session_skip() {
    let r = Radio::new();
    let ui = r.sim.readback();
    assert!(ui.contains("boot "), "{ui}");
    assert!(ui.contains("lookout="), "{ui}");
    assert!(ui.contains("sess n=0"), "{ui}");
}

#[test]
fn a_held_scan_does_not_stay_on_one_frequency() {
    let mut r = Radio::new();
    r.sim.radio_mut().carrier_on = 1;
    r.sim.jump(76);
    let mut hold = 0;
    for _ in 0..40 {
        r.wait(100);
        if let ferrite_app::screens::Screen::ScanSig(s) = r.sim.app().screen() {
            if s.page == 1 {
                hold = s.hold;
                break;
            }
        }
    }
    assert_ne!(hold, 0, "scan did not stop");
    // Leave the hit ignored so a later hold on it is not accepted, then keep sweeping.
    r.sim.app_mut().prefs.ignore_add(hold, 0);
    r.press(ferrite_core::keys::Key::Digit(1));
    let mut left = false;
    for _ in 0..120 {
        r.wait(100);
        let freq = r.sim.radio().live.slots[0].freq;
        let sweeping = matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 0);
        if freq != hold && (sweeping || freq != 0) {
            left = true;
            break;
        }
    }
    assert!(left, "scan stayed on the ignored frequency {hold}: {}", r.sim.screen_text());
    // While the screen says Sweeping, the slot must not sit on one frequency for more than a few seconds.
    let mut stuck_at = r.sim.radio().live.slots[0].freq;
    let mut stuck_ms = 0u32;
    for _ in 0..80 {
        r.wait(100);
        let sweeping = matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 0 && !s.paused);
        let freq = r.sim.radio().live.slots[0].freq;
        if sweeping && freq == stuck_at && freq != 0 {
            stuck_ms += 100;
            assert!(stuck_ms < 9_000, "sweep stayed on {freq} while Sweeping: {}", r.sim.screen_text());
        } else {
            stuck_at = freq;
            stuck_ms = 0;
        }
    }
}

#[test]
fn back_from_a_launcher_tool_returns_to_the_launcher() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(4));
    r.wait(80);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 25),
        "launcher did not open the survey: {}",
        r.sim.screen_text()
    );
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(text.contains("Lookout") && text.contains("RDS survey"), "BACK left the launcher: {text}");
    r.press(ferrite_core::keys::Key::Digit(3));
    r.wait(80);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(text.contains("Lookout") && text.contains("Activity"), "scan BACK left the launcher: {text}");
    r.press(ferrite_core::keys::Key::Digit(9));
    r.wait(200);
    let text = r.sim.screen_text();
    assert!(text.contains("Spectrum"), "{text}");
    r.press(ferrite_core::keys::Key::Up);
    r.wait(40);
    r.press(ferrite_core::keys::Key::Right);
    r.wait(40);
    let text = r.sim.screen_text();
    assert!(text.contains("thr") || text.contains("sql") || text.contains("band") || text.contains("step"), "{text}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(40);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(text.contains("Lookout"), "spectrum BACK left the launcher: {text}");
}

#[test]
fn back_goes_up_one_level() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(0));
    r.wait(80);
    assert!(r.sim.screen_text().contains("More tools"), "{}", r.sim.screen_text());
    // Last More tools row is Lookout tools, key 0.
    r.press(ferrite_core::keys::Key::Digit(0));
    r.wait(80);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 24),
        "Lookout tools did not open: {}",
        r.sim.screen_text()
    );
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    let text = r.sim.screen_text();
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 45 && s.sel == 9),
        "BACK from Lookout tools left More tools: {text}"
    );
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 44),
        "BACK from More tools left the launcher: {}",
        r.sim.screen_text()
    );
}

#[test]
fn back_from_the_label_picker_returns_to_scan_settings() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(200);
    r.press(ferrite_core::keys::Key::Digit(6));
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(80);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 37),
        "label picker did not open: {}",
        r.sim.screen_text()
    );
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 9),
        "BACK from the label picker left scan settings: {}",
        r.sim.screen_text()
    );
}

#[test]
fn battery_save_ok_opens_the_picker() {
    let mut r = Radio::new();
    r.menu("0 7 7 1");
    r.wait(200);
    let before = r.sim.screen_text();
    assert!(before.contains("Battery Save"), "{before}");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    let text = r.sim.screen_text();
    assert!(text.contains("Battery Save"), "picker did not open: {text}");
    assert!(text != before, "OK stayed on the settings list: {text}");
    assert!(text.contains("Off") || text.contains("Level") || text.contains("Save"), "{text}");
}

#[test]
fn quick_menu_footer_names_ok_and_up() {
    let mut r = Radio::new();
    r.home();
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    let texts = r.sim.screen_texts();
    let bar: Vec<_> = texts.iter().filter(|t| t.y0 >= ferrite_ui::widgets::HINT_BAR_Y).map(|t| t.s.as_str()).collect();
    assert!(bar.contains(&"OK"), "quick footer {bar:?}");
    assert!(bar.contains(&"UP"), "quick footer {bar:?}");
    assert!(bar.contains(&"BACK"), "quick footer {bar:?}");
}

#[test]
fn triangulate_with_a_fix_does_not_ask_for_one() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(400);
    let text = r.sim.screen_text();
    assert!(r.sim.app().gps_ok, "simulator has no fix");
    assert!(!text.contains("Need a GPS fix"), "{text}");
    assert!(text.contains("Held"), "{text}");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    let text = r.sim.screen_text();
    assert!(!text.contains("Need a GPS fix"), "{text}");
    assert!(text.contains("No readings yet") || text.contains("est radius") || text.contains("Need more readings"), "{text}");
}

#[test]
fn unattended_ignores_marine_dsc_and_lists_open_hits() {
    let mut r = Radio::new();
    r.sim.app_mut().prefs.unattended_dwell_s = 5;
    ferrite_app::screens::unattended::start(r.sim.app_mut());
    r.wait(50);
    let dsc = ferrite_core::lookout5::DSC_FREQ;
    ferrite_app::screens::unattended::interrupt(r.sim.app_mut(), dsc, -60);
    assert_eq!(r.sim.app().unattended.alerts, 0, "marine DSC raised an alert");
    let ham = ferrite_core::freq::mhz(52) + 38_000;
    r.sim.app_mut().lookout_hear(ferrite_core::sigint::KIND_HIT, ham, -70);
    r.sim.app_mut().unattended.seen[0] = ham;
    r.sim.app_mut().unattended.seen_n = 1;
    // The summary lists a frequency that has a count even before its open time is closed.
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(200);
    let text = r.sim.screen_text();
    assert!(text.contains("52.380"), "{text}");
    assert!(text.contains("x1"), "{text}");
    assert!(text.contains("Alerts 0"), "{text}");
}

#[test]
fn link_readout_shows_counts_heading_and_trail() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(200);
    r.sim.app_mut().trail_n = 2;
    r.sim.app_mut().trail[0] = (-40, 10);
    r.sim.app_mut().trail[1] = (0, 0);
    let ui = r.sim.readback();
    assert!(ui.contains("counts n="), "{ui}");
    assert!(ui.contains("head deg="), "{ui}");
    assert!(ui.contains("trail n=2"), "{ui}");
}

#[test]
fn launcher_keys_open_their_own_screens() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(120);
    let tri = r.sim.screen_text();
    assert!(tri.contains("Triangulate"), "launcher 5 did not open Triangulate: {tri}");
    assert!(!tri.contains("Hits log GPS") && !tri.contains("Hits omit GPS"), "launcher 5 opened GPS: {tri}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(6));
    r.wait(120);
    let close = r.sim.screen_text();
    assert!(close.contains("Close Call"), "launcher 6 did not open Close Call: {close}");
    assert!(!close.contains("Hits log GPS"), "launcher 6 opened GPS: {close}");
}

#[test]
fn gps_digit_keys_do_not_toggle_settings() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(7));
    r.wait(200);
    let before = r.sim.app().prefs.gps_log;
    let text = r.sim.screen_text();
    assert!(text.contains("GPS"), "{text}");
    r.press(ferrite_core::keys::Key::Digit(6));
    r.wait(80);
    assert_eq!(r.sim.app().prefs.gps_log, before, "digit 6 on the GPS page toggled hit logging");
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(120);
    let map = r.sim.screen_text();
    assert!(map.contains("Map"), "digit 5 on the GPS page did not open the map: {map}");
}

#[test]
fn graphic_screens_drop_repeated_hints() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(9));
    r.wait(80);
    let spectrum = r.sim.screen_text();
    assert!(spectrum.contains("Spectrum"), "{spectrum}");
    assert!(spectrum.contains("Sweeping"), "spectrum did not say it was sweeping: {spectrum}");
    assert!(!spectrum.contains("OK tune"), "spectrum body repeats the hint bar: {spectrum}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(0));
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(6));
    r.wait(400);
    let sats = r.sim.screen_text();
    assert!(sats.contains("Sat passes"), "{sats}");
    assert!(!sats.contains("OK tunes"), "sat passes body repeats the hint bar: {sats}");
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(7));
    r.wait(120);
    let radar = r.sim.screen_text();
    assert!(radar.contains("APRS radar"), "{radar}");
    assert!(radar.contains('N'), "radar has no north tick: {radar}");
    assert!(!radar.contains("OK Back"), "radar hint repeats Back: {radar}");
}

fn save_screen(r: &Radio, path: &str) {
    let px = r.sim.screen_rgb();
    let mut rgb = Vec::with_capacity(px.len() * 3);
    for c in px {
        rgb.push((c >> 16) as u8);
        rgb.push((c >> 8) as u8);
        rgb.push(c as u8);
    }
    if let Some(dir) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), 240, 320);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
}

#[test]
fn unattended_stays_lit_on_power_up_and_screen_dark_can_blank_it() {
    let mut boot = Radio::new();
    boot.home();
    boot.wait(40);
    ferrite_app::screens::unattended::arm_countdown(boot.sim.app_mut());
    boot.wait(3_200);
    assert!(boot.sim.app().unattended.on, "power-up did not start the watch");
    assert!(!boot.sim.app().v5.dark, "power-up start blanked the watch");
    let text = boot.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("Pass"), "{text}");

    let mut dark = Radio::new();
    dark.sim.jump(76);
    dark.press(ferrite_core::keys::Key::Digit(8));
    dark.press(ferrite_core::keys::Key::Digit(8));
    dark.wait(80);
    dark.sim.app_mut().prefs.unattended_screen = false;
    dark.sim.app_mut().prefs.unattended_dwell_s = 5;
    dark.press(ferrite_core::keys::Key::Menu);
    dark.wait(200);
    assert!(dark.sim.app().unattended.on && dark.sim.app().v5.dark, "Screen dark did not blank the watch");
}

#[test]
fn unattended_live_view_screenshots() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.press(ferrite_core::keys::Key::Digit(8));
    r.press(ferrite_core::keys::Key::Digit(8));
    r.wait(80);
    for _ in 0..7 {
        r.press(ferrite_core::keys::Key::Down);
    }
    r.wait(40);
    let settings = r.sim.screen_text();
    assert!(settings.contains("Screen dark") && settings.contains("Off"), "{settings}");
    save_screen(&r, "/opt/cursor/artifacts/lookout-v10.1/unattended_settings_screen_dark_v101.png");
    for _ in 0..7 {
        r.press(ferrite_core::keys::Key::Up);
    }
    r.wait(40);
    r.sim.app_mut().prefs.unattended_dwell_s = 8;
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(400);
    r.sim.radio_mut().carrier_on = 1;
    r.wait(1_200);
    let text = r.sim.screen_text();
    assert!(text.contains("Unattended") && text.contains("Hits") && text.contains("Batt"), "{text}");
    assert!(text.contains("dBm") && text.contains("GPS"), "{text}");
    assert!(!r.sim.app().v5.dark, "live view blanked");
    save_screen(&r, "/opt/cursor/artifacts/lookout-v10.1/unattended_live_watch_v101.png");
    r.wait(2_000);
    save_screen(&r, "/opt/cursor/artifacts/lookout-v10.1/unattended_live_watch_later_v101.png");
}

#[test]
fn a_hit_continues_above_the_carrier() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(300);
    let lo = match r.sim.app().screen() {
        ferrite_app::screens::Screen::ScanSig(s) => {
            ferrite_core::sigint::profile_segment_wx(ferrite_core::sigint::Profile::from_id(s.profile), s.seg, r.sim.app().prefs.scan_wx)
                .map(|g| g.lo)
                .unwrap_or(0)
        }
        _ => 0,
    };
    r.sim.radio_mut().carrier_on = 1;
    let mut hold = 0;
    for _ in 0..50 {
        r.wait(100);
        if let ferrite_app::screens::Screen::ScanSig(s) = r.sim.app().screen() {
            if s.page == 1 {
                hold = s.hold;
                break;
            }
        }
    }
    assert_ne!(hold, 0, "scan did not stop on the carrier");
    r.sim.radio_mut().carrier_on = 0;
    r.sim.radio_mut().quiet = true;
    r.press(ferrite_core::keys::Key::Digit(1));
    let mut resumed = 0;
    for _ in 0..80 {
        r.wait(100);
        if matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 0) {
            resumed = r.sim.radio().live.slots[0].freq;
            if resumed != 0 && resumed != hold {
                break;
            }
        }
    }
    assert!(resumed > hold, "resume went back to the range start {lo}: hold {hold} now {resumed}");
}

#[test]
fn triangulate_starts_held_and_logs_on_a_two_second_clock() {
    let mut r = Radio::new();
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(ferrite_core::keys::Key::Exit);
    r.wait(80);
    r.press(ferrite_core::keys::Key::Digit(5));
    r.wait(200);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 27 && s.paused),
        "triangulate opened running: {}",
        r.sim.screen_text()
    );
    r.wait(2_500);
    assert_eq!(r.sim.app().v5.read_n, 0, "held triangulate still logged");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(2_200);
    let n = r.sim.app().v5.read_n;
    assert!(n >= 1, "started triangulate logged nothing");
    r.wait(500);
    assert!(r.sim.app().v5.read_n <= n + 1, "triangulate logged faster than every 2 s: {} then {}", n, r.sim.app().v5.read_n);
}

#[test]
fn unattended_noaa_and_aprs_use_the_channel_frequencies() {
    let mut r = Radio::new();
    r.sim.app_mut().prefs.scan_wx = true;
    r.sim.app_mut().prefs.unattended_dwell_s = 5;
    ferrite_app::screens::unattended::start(r.sim.app_mut());
    let wx = ferrite_core::freq::mhz(162) + 55_000;
    let aprs = ferrite_core::freq::mhz(144) + 39_000;
    let mut saw_wx = false;
    let mut saw_aprs = false;
    for _ in 0..80 {
        r.wait(500);
        match r.sim.app().unattended.step {
            4 => {
                saw_wx = r.sim.radio().live.slots[r.sim.app().active() as usize].freq == wx;
                if saw_wx {
                    break;
                }
            }
            5.. => break,
            _ => {}
        }
    }
    assert!(saw_wx, "NOAA watch tuned {}", r.sim.radio().live.slots[0].freq);
    for _ in 0..20 {
        r.wait(500);
        if r.sim.app().unattended.step == 5 {
            saw_aprs = r.sim.radio().live.slots[r.sim.app().active() as usize].freq == aprs;
            if saw_aprs {
                break;
            }
        }
    }
    assert!(saw_aprs, "APRS watch tuned {}", r.sim.radio().live.slots[0].freq);
}

#[test]
fn unattended_scan_resumes_the_band_it_left() {
    let mut r = Radio::new();
    r.sim.radio_mut().quiet = true;
    r.sim.app_mut().prefs.unattended_dwell_s = 5;
    ferrite_app::screens::unattended::start(r.sim.app_mut());
    r.wait(4_000);
    assert_ne!(r.sim.radio().live.slots[0].freq, 0, "scan had not started");
    for _ in 0..20 {
        r.wait(100);
        if r.sim.app().unattended.step != 0 {
            break;
        }
    }
    let left_seg = r.sim.app().unattended.scan_seg[0];
    let left_freq = r.sim.app().unattended.scan_freq[0];
    assert_ne!(left_seg, 0, "the first scan never left its opening segment");
    // Seven more 5 s steps bring the rotation back to the first scan.
    for _ in 0..90 {
        r.wait(500);
        if r.sim.app().unattended.step == 0 && r.sim.app().unattended.passes >= 2 {
            break;
        }
    }
    assert_eq!(r.sim.app().unattended.step, 0, "watch did not return to the first scan");
    let seg = match r.sim.app().screen() {
        ferrite_app::screens::Screen::ScanSig(s) => s.seg,
        _ => 99,
    };
    assert_eq!(seg, left_seg, "the scan reopened at segment {seg}, not the saved segment {left_seg}");
    r.wait(300);
    let freq = r.sim.radio().live.slots[0].freq;
    assert!(freq.abs_diff(left_freq) <= 5_000 || freq >= left_freq, "resume jumped back: left {left_freq} now {freq}");
}

#[test]
fn ignore_list_scrolls_the_selected_row_into_view() {
    let mut r = Radio::new();
    for i in 0..10u32 {
        let f = ferrite_core::freq::mhz(146) + 10_000 + i * 1_000;
        assert!(r.sim.app_mut().prefs.ignore_add(f, ferrite_core::sigint::TAG_USER));
    }
    r.run("menu 0 4 9 5");
    r.wait(200);
    let first = r.sim.screen_text();
    assert!(first.contains("Ignore list"), "{first}");
    assert!(first.contains("146.100"), "{first}");
    assert!(!first.contains("146.180"), "the ninth row was already on screen: {first}");
    for _ in 0..8 {
        r.press(ferrite_core::keys::Key::Down);
    }
    r.wait(80);
    assert!(
        matches!(r.sim.app().screen(), ferrite_app::screens::Screen::ScanSig(s) if s.page == 10 && s.sel == 8),
        "selection did not reach the ninth row: {}",
        r.sim.screen_text()
    );
    let text = r.sim.screen_text();
    assert!(text.contains("146.180"), "the selected row stayed off screen: {text}");
    r.press(ferrite_core::keys::Key::Menu);
    r.wait(80);
    let left = r.sim.app().prefs.ignore_n;
    assert_eq!(left, 9, "OK did not drop the selected row");
    assert!(
        !r.sim.app().prefs.ignore[..left as usize].iter().any(|&(f, _)| f == ferrite_core::freq::mhz(146) + 18_000),
        "OK dropped a different row"
    );
}

fn feed_link(r: &mut Radio, seq: u8, ty: u8, payload: &[u8]) {
    let mut w = [0u8; ferrite_core::link::MAX_WIRE];
    let n = ferrite_core::link::build(ty, seq, payload, &mut w).unwrap();
    r.sim.term_feed(&w[..n]);
    r.wait(80);
    let _ = r.sim.term_take();
}
