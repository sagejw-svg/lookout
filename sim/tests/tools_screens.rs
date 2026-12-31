//! Tool-screen status names, soft keys, Yagi compass, Imperial radius, and the DSC activity line.
mod common;

use common::Radio;
use ferrite_core::keys::Key;
use ferrite_ui::widgets::HINT_BAR_Y;

fn open_launcher(r: &mut Radio) {
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(Key::Exit);
    r.wait(80);
}

fn status_name(r: &mut Radio) -> String {
    r.sim
        .screen_texts()
        .into_iter()
        .find(|t| t.y1 <= 22 && t.x0 < 80)
        .map(|t| t.s)
        .unwrap_or_default()
}

fn footer(r: &mut Radio) -> String {
    r.sim
        .screen_texts()
        .into_iter()
        .filter(|t| t.y0 >= HINT_BAR_Y)
        .map(|t| t.s)
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn tool_screens_name_the_tool_and_keep_one_back() {
    let shots: &[(&[Key], &str, &str, &str)] = &[
        (&[], "Launcher", "Lookout", "BACK Home"),
        (&[Key::Digit(4)], "RDS survey", "RDS", "BACK Back"),
        (&[Key::Digit(5)], "Triangulate", "Triang", "BACK Back"),
        (&[Key::Digit(6)], "Close Call", "Close", "BACK Back"),
        (&[Key::Digit(0)], "More tools", "More", "BACK Back"),
        (&[Key::Digit(0), Key::Digit(2)], "Yagi bearing", "Yagi", "BACK Back"),
        (&[Key::Digit(0), Key::Digit(3)], "DSC watch", "DSC", "BACK Back"),
        (&[Key::Digit(0), Key::Digit(4)], "LoRa watch", "LoRa", "BACK Back"),
        (&[Key::Digit(0), Key::Digit(7)], "APRS radar", "APRS", "BACK Back"),
        (&[Key::Digit(0), Key::Digit(8)], "CW reader", "CW", "BACK Back"),
        (&[Key::Digit(0), Key::Digit(9)], "Trainer", "Trainer", "BACK Back"),
        (&[Key::Digit(0), Key::Digit(0)], "Lookout tools", "Tools", "BACK Back"),
    ];
    for &(keys, name, short, back) in shots {
        let mut r = Radio::new();
        open_launcher(&mut r);
        for &k in keys {
            r.press(k);
            r.wait(160);
        }
        let status = status_name(&mut r);
        let foot = footer(&mut r);
        let text = r.sim.screen_text();
        assert!(status == name || status == short, "{name} status was {status:?}: {text}");
        assert_ne!(status, "Scan", "{name} status still says Scan: {text}");
        assert!(foot.contains(back), "{name} footer {foot:?}");
        assert!(!foot.contains("UP Back"), "{name} footer repeats Back: {foot}");
        assert!(!foot.contains("OK Back"), "{name} footer repeats Back: {foot}");
        assert_eq!(foot.matches("Next").count(), if name == "LoRa watch" { 1 } else { foot.matches("Next").count() }, "{name} footer {foot}");
        if name == "LoRa watch" {
            assert!(!foot.contains("UP"), "LoRa footer {foot}");
        }
        if name == "Yagi bearing" {
            assert!(text.contains('N') && text.contains('E') && text.contains('S') && text.contains('W'), "{text}");
            assert!(text.contains("no peak yet"), "Yagi should say no peak yet before a sweep: {text}");
            assert!(!text.contains("Peak -127"), "Yagi still shows Peak -127: {text}");
        }
    }
}

#[test]
fn triangulate_radius_follows_imperial_units() {
    let mut r = Radio::new();
    r.menu("0 6 4");
    r.wait(150);
    r.press(Key::Right);
    r.wait(150);
    open_launcher(&mut r);
    r.press(Key::Digit(5));
    r.wait(200);
    {
        let app = r.sim.app_mut();
        let (lat, lon) = (app.gps_lat, app.gps_lon);
        app.v5.read_n = 3;
        for read in app.v5.reads.iter_mut().take(3) {
            *read = ferrite_core::lookout5::Reading { lat, lon, rssi: -70 };
        }
    }
    r.wait(200);
    let text = r.sim.screen_text();
    assert!(text.contains("est radius 164 ft"), "{text}");
    assert!(!text.contains("50 m"), "{text}");
}

#[test]
fn dsc_activity_leaves_the_soft_keys_visible() {
    let mut r = Radio::new();
    open_launcher(&mut r);
    r.press(Key::Digit(0));
    r.wait(80);
    r.press(Key::Digit(3));
    r.wait(400);
    r.sim.radio_mut().carrier_on = 1;
    r.wait(800);
    let text = r.sim.screen_text();
    let foot = footer(&mut r);
    assert!(text.contains("Activity heard"), "{text}");
    assert!(!text.contains("Ch 70 activity"), "toast covered the hints: {text}");
    assert!(foot.contains("BACK"), "{foot}");
}

#[test]
fn daylight_home_hold_hint_is_dark_on_white() {
    let mut r = Radio::new();
    r.home();
    r.sim.app_mut().settings_mut().theme = 1;
    r.wait(250);
    let px = r.sim.screen_rgb();
    let mut darkest = 255u32;
    for y in 280..298 {
        for x in 8..70 {
            let c = px[y * 240 + x];
            let lum = ((c >> 16) & 255) + ((c >> 8) & 255) + (c & 255);
            darkest = darkest.min(lum);
        }
    }
    assert!(darkest < 80, "Hold ABC ink is too light: {darkest}");
}
