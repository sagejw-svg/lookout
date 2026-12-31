//! GPS screens stay until BACK, including while a fix is coming in, and short BACK leaves GPS position.

mod common;

use common::Radio;
use ferrite_app::screens::Screen;
use ferrite_core::keys::Key;

fn lookout_gps(r: &mut Radio) {
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(Key::Exit);
    r.wait(80);
    r.press(Key::Digit(7));
    r.wait(200);
}

fn page(r: &Radio) -> Option<u8> {
    match r.sim.app().screen() {
        Screen::ScanSig(s) => Some(s.page),
        _ => None,
    }
}

fn stay(r: &mut Radio, ms: u32, want: &str) {
    let end = r.t + ms;
    while r.t < end {
        r.wait(250);
        let name = r.sim.screen_name();
        let pg = page(r);
        let ok = name == want || (want == "GPS" && pg == Some(17)) || (want == "Map" && pg == Some(18));
        assert!(ok, "left {want} for {name} page {pg:?}: {}", r.sim.screen_text());
    }
}

#[test]
fn gps_screens_stay_and_short_back_leaves_position() {
    // Lookout GPS and the map stay through a lost fix, a new fix, and the menu timeout.
    let mut r = Radio::new();
    lookout_gps(&mut r);
    assert_eq!(page(&r), Some(17), "{}", r.sim.screen_text());
    r.sim.app_mut().settings_mut().gps = ferrite_app::settings::GPS_OFF;
    r.sim.store().extra.fix.set(None);
    r.wait(400);
    stay(&mut r, 2_000, "GPS");
    r.sim.app_mut().settings_mut().gps = ferrite_app::settings::GPS_ON;
    r.wait(400);
    stay(&mut r, 2_000, "GPS");
    r.press(Key::Digit(5));
    r.wait(200);
    assert_eq!(page(&r), Some(18), "{}", r.sim.screen_text());
    stay(&mut r, 32_000, "Map");
    r.press(Key::Exit);
    r.wait(200);
    assert_eq!(page(&r), Some(17), "{}", r.sim.screen_text());

    // A cold start: the fix arrives while Lookout GPS is open, and the page stays.
    let mut cold = Radio::new();
    cold.sim.gps_model(Some(false));
    lookout_gps(&mut cold);
    stay(&mut cold, 40_000, "GPS");
    cold.press(Key::Digit(5));
    cold.wait(200);
    stay(&mut cold, 4_000, "Map");

    // The GPS group and GPS options used to return home after 30 s.
    let mut menu = Radio::new();
    menu.run("menu 0 6");
    menu.wait(200);
    assert_eq!(menu.sim.screen_name(), "Settings group", "{}", menu.sim.screen_text());
    stay_name(&mut menu, 35_000, "Settings group");
    menu.run("menu 0 6 2");
    menu.wait(200);
    assert_eq!(menu.sim.screen_name(), "GPS position", "{}", menu.sim.screen_text());
    stay_name(&mut menu, 35_000, "GPS position");
    menu.hold(Key::Menu);
    menu.wait(200);
    assert_eq!(menu.sim.screen_name(), "Options", "{}", menu.sim.screen_text());
    stay_name(&mut menu, 35_000, "Options");
    menu.press(Key::Exit);
    menu.wait(200);
    assert_eq!(menu.sim.screen_name(), "GPS position", "{}", menu.sim.screen_text());

    // Short BACK leaves GPS position, including the first BACK after the screen dimmed.
    let mut pos = Radio::new();
    pos.run("menu 0 6 2");
    pos.wait(200);
    pos.press(Key::Exit);
    pos.wait(200);
    assert_eq!(pos.sim.screen_name(), "Settings group", "{}", pos.sim.screen_text());

    let mut dim = Radio::new();
    dim.sim.app_mut().settings_mut().wake_on = 0;
    dim.sim.app_mut().settings_mut().dim = true;
    dim.run("menu 0 6 2");
    dim.wait(200);
    dim.sim.app_mut().backlight_out();
    dim.wait(100);
    assert!(!dim.sim.app().dimmed() && !dim.sim.app().dark(), "GPS position dimmed while waiting");
    dim.press(Key::Exit);
    dim.wait(200);
    assert_ne!(dim.sim.screen_name(), "GPS position", "short BACK stayed: {}", dim.sim.screen_text());

    // Reached after Lookout: short BACK still leaves.
    let mut from = Radio::new();
    lookout_gps(&mut from);
    from.home();
    from.run("menu 0 6 2");
    from.wait(200);
    assert_eq!(from.sim.screen_name(), "GPS position");
    from.press(Key::Exit);
    from.wait(200);
    assert_ne!(from.sim.screen_name(), "GPS position", "{}", from.sim.screen_text());
}

fn stay_name(r: &mut Radio, ms: u32, want: &str) {
    let end = r.t + ms;
    while r.t < end {
        r.wait(250);
        assert_eq!(r.sim.screen_name(), want, "{}", r.sim.screen_text());
    }
}
