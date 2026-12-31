//! Lookout lists and Ferrite menus: DOWN moves down, UP moves up, entry is the first or last-used row,
//! and the selected row is an inverted bar.
mod common;

use common::Radio;
use ferrite_app::screens::Screen;
use ferrite_core::keys::Key;
use ferrite_core::sigint::Hit;
fn open_launcher(r: &mut Radio) {
    r.home();
    r.stop_c_scan();
    r.wait(1_100);
    r.press(Key::Exit);
    r.wait(80);
}

fn sel(r: &Radio) -> u16 {
    match r.sim.app().screen() {
        Screen::ScanSig(s) => s.sel,
        other => panic!("not a Lookout page: {other:?}"),
    }
}

fn page(r: &Radio) -> u8 {
    match r.sim.app().screen() {
        Screen::ScanSig(s) => s.page,
        other => panic!("not a Lookout page: {other:?}"),
    }
}

fn blue_pixels(r: &Radio, y0: usize, y1: usize) -> usize {
    let px = r.sim.screen_rgb();
    let mut n = 0usize;
    for y in y0..y1 {
        for x in 4..236 {
            let c = px[y * 240 + x];
            let (red, green, blue) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
            if blue > 200 && green > 120 && red < 120 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn more_tools_starts_on_the_first_row_and_arrows_match_the_list() {
    let mut r = Radio::new();
    open_launcher(&mut r);
    r.press(Key::Digit(0));
    r.wait(80);
    assert_eq!(page(&r), 45, "{}", r.sim.screen_text());
    assert_eq!(sel(&r), 0, "More tools did not start on Hit log");
    let text = r.sim.screen_text();
    assert!(text.contains("1 Hit log") && text.contains("0 Lookout tools"), "{text}");
    assert!(!text.contains("UP Next"), "More tools still says UP Next: {text}");
    assert!(blue_pixels(&r, 48, 68) > 80, "More tools selected row is not an inverted bar");

    r.press(Key::Down);
    r.wait(40);
    assert_eq!(sel(&r), 1, "DOWN did not move down More tools");
    r.press(Key::Down);
    r.wait(40);
    assert_eq!(sel(&r), 2, "DOWN did not keep moving down More tools");
    r.press(Key::Up);
    r.wait(40);
    assert_eq!(sel(&r), 1, "UP did not move up More tools");

    r.press(Key::Up);
    r.wait(40);
    assert_eq!(sel(&r), 0);
    r.press(Key::Up);
    r.wait(40);
    assert_eq!(sel(&r), 0, "UP from the first More tools row should stay on Hit log");
    r.press(Key::Menu);
    r.wait(80);
    assert_eq!(page(&r), 2, "UP then OK on a fresh More tools list should open Hit log: {}", r.sim.screen_text());
}

#[test]
fn more_tools_digits_match_the_rows() {
    let rows = [
        (Key::Digit(1), 2, "Hit log"),
        (Key::Digit(2), 28, "Yagi bearing"),
        (Key::Digit(3), 29, "DSC watch"),
        (Key::Digit(4), 33, "LoRa watch"),
        (Key::Digit(5), 47, "Geiger"),
        (Key::Digit(6), 48, "Sat passes"),
        (Key::Digit(7), 49, "APRS radar"),
        (Key::Digit(8), 50, "CW reader"),
        (Key::Digit(9), 51, "Trainer"),
        (Key::Digit(0), 24, "Lookout tools"),
    ];
    for (key, want, name) in rows {
        let mut r = Radio::new();
        open_launcher(&mut r);
        r.press(Key::Digit(0));
        r.wait(60);
        r.press(key);
        r.wait(80);
        assert_eq!(page(&r), want, "{name} did not open: {}", r.sim.screen_text());
    }
}

#[test]
fn launcher_starts_on_last_and_down_moves_down() {
    let mut r = Radio::new();
    open_launcher(&mut r);
    assert_eq!(page(&r), 44);
    assert_eq!(sel(&r), 0, "launcher did not start on the Last row");
    assert!(blue_pixels(&r, 48, 66) > 80, "launcher selected row is not an inverted bar");
    r.press(Key::Down);
    r.wait(40);
    assert_eq!(sel(&r), 1, "DOWN did not move from Last to the first tile");
    r.press(Key::Up);
    r.wait(40);
    assert_eq!(sel(&r), 0, "UP did not move back to Last");
}

#[test]
fn lookout_tools_sat_passes_and_hit_log_follow_the_same_arrows() {
    let mut r = Radio::new();
    open_launcher(&mut r);
    r.press(Key::Digit(0));
    r.wait(60);
    r.press(Key::Digit(0));
    r.wait(80);
    assert_eq!(page(&r), 24, "{}", r.sim.screen_text());
    assert_eq!(sel(&r), 0, "Lookout tools did not start on the first row");
    assert!(blue_pixels(&r, 48, 68) > 80, "Lookout tools selected row is not an inverted bar");
    r.press(Key::Down);
    r.wait(40);
    assert_eq!(sel(&r), 1, "DOWN did not move down Lookout tools");
    r.press(Key::Up);
    r.wait(40);
    assert_eq!(sel(&r), 0, "UP did not move up Lookout tools");
    r.press(Key::Exit);
    r.wait(60);
    assert_eq!(page(&r), 45);
    assert_eq!(sel(&r), 9, "BACK did not restore the Lookout tools row on More tools");

    r.press(Key::Digit(6));
    r.wait(80);
    assert_eq!(page(&r), 48, "{}", r.sim.screen_text());
    assert_eq!(sel(&r), 0, "Sat passes did not start on the first row");
    let sats = r.sim.screen_text();
    if !sats.contains("No passes") {
        assert!(blue_pixels(&r, 52, 69) > 40, "Sat passes selected row is not an inverted bar");
        r.press(Key::Down);
        r.wait(40);
        let after_down = sel(&r);
        r.press(Key::Up);
        r.wait(40);
        assert_eq!(sel(&r), 0, "UP did not move up Sat passes");
        assert!(after_down <= 1, "DOWN moved Sat passes the wrong way: {after_down}");
    }
    r.press(Key::Exit);
    r.wait(60);
    assert_eq!(page(&r), 45);
    assert_eq!(sel(&r), 5, "BACK did not restore Sat passes on More tools");

    {
        let app = r.sim.app_mut();
        app.sigint.clear();
        assert!(app.sigint.note(Hit::heard(146_520_000, 1, 0, -70, 0, [0; 8], 0)));
        assert!(app.sigint.note(Hit::heard(146_940_000, 1, 0, -68, 0, [0; 8], 0)));
    }
    r.press(Key::Digit(1));
    r.wait(80);
    assert_eq!(page(&r), 2, "{}", r.sim.screen_text());
    assert_eq!(sel(&r), 0, "Hit log did not start on the first row");
    assert!(blue_pixels(&r, 46, 64) > 80, "Hit log selected row is not an inverted bar");
    r.press(Key::Down);
    r.wait(40);
    assert_eq!(sel(&r), 1, "DOWN did not move down the Hit log");
    r.press(Key::Up);
    r.wait(40);
    assert_eq!(sel(&r), 0, "UP did not move up the Hit log");
}

#[test]
fn ferrite_menu_down_moves_down_and_starts_on_the_first_row() {
    let mut r = Radio::new();
    r.home();
    r.press(Key::Menu);
    r.wait(80);
    let row = match r.sim.app().screen() {
        Screen::Quick(q) => q.row,
        other => panic!("MENU did not open the Ferrite quick menu: {other:?}"),
    };
    assert_eq!(row, 0, "Ferrite quick menu did not start on the first row");
    r.press(Key::Down);
    r.wait(40);
    let row = match r.sim.app().screen() {
        Screen::Quick(q) => q.row,
        other => panic!("DOWN left the Ferrite quick menu: {other:?}"),
    };
    assert_eq!(row, 1, "DOWN did not move down the Ferrite quick menu");
    r.press(Key::Up);
    r.wait(40);
    let row = match r.sim.app().screen() {
        Screen::Quick(q) => q.row,
        other => panic!("UP left the Ferrite quick menu: {other:?}"),
    };
    assert_eq!(row, 0, "UP did not move up the Ferrite quick menu");

    r.menu("0 1");
    r.wait(80);
    let row = match r.sim.app().screen() {
        Screen::Group(g) => g.row,
        other => panic!("MENU 0 1 did not open a Ferrite group: {other:?}"),
    };
    assert_eq!(row, 0, "Ferrite group did not start on the first row");
    r.press(Key::Down);
    r.wait(40);
    let row = match r.sim.app().screen() {
        Screen::Group(g) => g.row,
        other => panic!("DOWN left the Ferrite group: {other:?}"),
    };
    assert_eq!(row, 1, "DOWN did not move down the Ferrite group");
    r.press(Key::Up);
    r.wait(40);
    let row = match r.sim.app().screen() {
        Screen::Group(g) => g.row,
        other => panic!("UP left the Ferrite group: {other:?}"),
    };
    assert_eq!(row, 0, "UP did not move up the Ferrite group");
}
