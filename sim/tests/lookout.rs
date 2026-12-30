//! The activity scan keeps running when flash writes are refused, as on the bring-up image.

mod common;
use common::Radio;

#[test]
fn sweep_moves_off_the_home_frequency() {
    let mut r = Radio::new();
    r.sim.jump(76);
    r.wait(1000);
    let text = r.sim.screen_text();
    assert!(text.contains("162.400"), "{text}");
    assert!(text.contains("NOAA WX1"), "{text}");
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
        matches!(screen, ferrite_app::screens::Screen::ScanSig(s) if s.page == 0),
        "monitor stopped the sweep"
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
    assert!(r.sim.radio().live.slots[0].scanning, "sweep did not resume");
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
