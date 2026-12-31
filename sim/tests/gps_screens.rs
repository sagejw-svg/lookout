//! Lookout GPS status, NMEA wrap, and the map, on the simulator's sample fix.
mod common;

use common::Radio;
use ferrite_core::keys::Key;

fn save(r: &Radio, path: &str) {
    let px = r.sim.screen_rgb();
    let mut rgb = Vec::with_capacity(px.len() * 3);
    for c in px {
        rgb.push((c >> 16) as u8);
        rgb.push((c >> 8) as u8);
        rgb.push(c as u8);
    }
    let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), 240, 320);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
}

fn open_gps(r: &mut Radio) {
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(Key::Exit);
    r.wait(80);
    r.press(Key::Digit(7));
    r.wait(1_200);
}

#[test]
fn gps_status_nmea_and_map() {
    let mut r = Radio::new();
    open_gps(&mut r);
    let status = r.sim.screen_text();
    assert!(status.contains("GPS"), "{status}");
    assert!(status.contains("Alt 74 m"), "sample fix altitude is the GGA metres, not metres plus geoid: {status}");
    let mut imperial_radio = Radio::new();
    imperial_radio.menu("0 6 4");
    imperial_radio.wait(200);
    // Units cycles metric, imperial, nautical. One step from the default is imperial.
    imperial_radio.press(Key::Right);
    imperial_radio.wait(200);
    open_gps(&mut imperial_radio);
    let imperial = imperial_radio.sim.screen_text();
    assert!(imperial.contains("ft") && imperial.contains("mph"), "imperial units: {imperial}");
    assert!(!imperial.contains("km/h"), "imperial units still metric: {imperial}");
    imperial_radio.press(Key::Digit(5));
    imperial_radio.wait(200);
    let imperial_map = imperial_radio.sim.screen_text();
    assert!(imperial_map.contains("mi") || imperial_map.contains("ft"), "imperial map: {imperial_map}");
    assert!(!imperial_map.contains(" km"), "imperial map still metric: {imperial_map}");
    assert!(!status.contains("Alt -"), "{status}");
    let sats = status.lines().find(|l| l.contains("Sats")).unwrap_or("");
    if let Some(rest) = sats.strip_prefix("Sats ") {
        let mut parts = rest.split(" used ");
        let view: u8 = parts.next().unwrap_or("0").trim().parse().unwrap_or(0);
        let used: u8 = parts.next().unwrap_or("0").trim().parse().unwrap_or(0);
        assert!(used <= view, "used {used} above in view {view}: {status}");
    }
    let back = r.sim.screen_texts().into_iter().find(|t| t.s == "BACK").expect("BACK");
    assert!(back.x1 <= 232, "BACK ends at {}, flush with the edge", back.x1);
    std::fs::create_dir_all("/tmp/gps-after").unwrap();
    save(&r, "/tmp/gps-after/status.png");
    std::fs::write("/tmp/gps-after/status.txt", &status).unwrap();

    r.press(Key::Digit(5));
    r.wait(200);
    let map = r.sim.screen_text();
    assert!(map.contains("Map") && map.contains("Zoom"), "{map}");
    assert!(map.contains('N'), "north mark: {map}");
    assert!(map.contains("km") || map.contains(" m"), "scale: {map}");
    assert!(!map.contains("OK Next") || map.matches("Next").count() == 1, "map hint repeats Next: {map}");
    save(&r, "/tmp/gps-after/map.png");
    std::fs::write("/tmp/gps-after/map.txt", &map).unwrap();
    r.press(Key::Right);
    r.wait(200);
    let zoomed = r.sim.screen_text();
    save(&r, "/tmp/gps-after/map-zoom.png");
    std::fs::write("/tmp/gps-after/map-zoom.txt", &zoomed).unwrap();
    assert!(map.contains("1.0 km") || map.contains("1 km"), "default zoom is a 1 km half-width: {map}");
    assert!(zoomed.contains("500 m"), "Right zooms in: {zoomed}");

    // A short track and one GPS-stamped hit, so the map markers can be seen.
    {
        let app = r.sim.app_mut();
        let (lat, lon) = (app.gps_lat, app.gps_lon);
        app.trail_n = 4;
        app.trail[0] = (-180, -220);
        app.trail[1] = (-90, -120);
        app.trail[2] = (40, -40);
        app.trail[3] = (0, 0);
        let mut hit = ferrite_core::sigint::Hit::heard(146_520_000, 12, 8 * 60, -70, 1000, *b"\0\0\0\0\0\0\0\0", 0);
        hit.gps = true;
        hit.lat = lat + 20_000;
        hit.lon = lon + 16_000;
        app.sigint.note(hit);
    }
    r.wait(200);
    save(&r, "/tmp/gps-after/map-track.png");

    r.press(Key::Digit(5));
    r.wait(200);
    r.press(Key::Digit(5));
    r.wait(1_200);
    let nmea = r.sim.screen_text();
    assert!(nmea.contains("NMEA"), "{nmea}");
    assert!(nmea.contains("GNGGA"), "{nmea}");
    assert!(!nmea.contains("..."), "long sentences wrap instead of ending in dots: {nmea}");
    // The sample GGA is longer than one line; the wrapped tail stays on screen.
    assert!(nmea.contains("-34.0") || nmea.contains("M,-34"), "GGA tail wrapped into view: {nmea}");
    save(&r, "/tmp/gps-after/nmea.png");
    std::fs::write("/tmp/gps-after/nmea.txt", &nmea).unwrap();

    // The filmed scan footer put BACK Exit against the right edge.
    let mut scan_radio = Radio::new();
    scan_radio.sim.jump(76);
    scan_radio.wait(400);
    let scan = scan_radio.sim.screen_text();
    assert!(scan.contains("BACK Exit"), "{scan}");
    let back = scan_radio.sim.screen_texts().into_iter().find(|t| t.s == "BACK").expect("BACK");
    assert!(back.x1 <= 232, "scan BACK ends at {}, flush with the edge", back.x1);
    save(&scan_radio, "/tmp/gps-after/scan.png");
    std::fs::write("/tmp/gps-after/scan.txt", &scan).unwrap();
}
