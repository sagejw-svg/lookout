//! Footers: OK/MENU over the left key, UP or the D-pad arrows over the centre key, BACK over the right key.
//! Side keys and digits stay on the line above those slots.
mod common;

use common::Radio;
use ferrite_core::keys::Key;
use ferrite_ui::panel::W;
use ferrite_ui::widgets::{HINT_BAR_Y, HINT_Y};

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

fn arrows(s: &str) -> bool {
    s.as_bytes().iter().any(|&c| (0x18..=0x1b).contains(&c))
}

fn slot_of_text(s: &str) -> Option<usize> {
    if arrows(s) || s == "Knob" || s.starts_with("Knob ") {
        return Some(1);
    }
    let key = s.split_whitespace().next().unwrap_or(s);
    match key {
        "OK" | "MENU" | "Push" => Some(0),
        "UP" => Some(1),
        "BACK" | "EXIT" => Some(2),
        _ if s.starts_with("Hold BACK") || s.starts_with("Hold EXIT") => Some(2),
        _ if s.starts_with("Hold MENU") || s.starts_with("Hold OK") || s.starts_with("Hold Push") => Some(0),
        _ => None,
    }
}

fn extra_key(s: &str) -> bool {
    s.starts_with("SIDE")
        || s.starts_with("P1")
        || s.starts_with("P2")
        || s.starts_with("0-9")
        || s == "#"
        || s == "*"
        || s.starts_with("Hold 9")
        || s.starts_with("Hold #")
}

/// Returns why this screen's footer breaks the slot rule, if it does.
fn footer_fault(r: &mut Radio) -> Option<String> {
    if r.sim.dark() {
        return None;
    }
    let texts = r.sim.screen_texts();
    let slots: Vec<_> = texts.iter().filter(|t| t.y0 >= HINT_BAR_Y).collect();
    if slots.is_empty() {
        let name = r.screen();
        if name == "Power" || name.contains("Battery") {
            return None;
        }
        return Some(format!("{name}: no key slots"));
    }
    let third = W / 3;
    for t in &slots {
        if extra_key(&t.s) {
            return Some(format!("{}: {:?} is in a key slot", r.screen(), t.s));
        }
        let Some(slot) = slot_of_text(&t.s) else { continue };
        let mid = (t.x0 + t.x1) / 2;
        let ok = match slot {
            0 => mid < third + 8,
            1 => mid > third - 8 && mid < 2 * third + 8,
            _ => mid > 2 * third - 8,
        };
        if !ok {
            return Some(format!("{}: {:?} centre {mid} is not in slot {slot}", r.screen(), t.s));
        }
    }
    for t in texts.iter().filter(|t| t.y0 >= HINT_Y && t.y0 < HINT_BAR_Y) {
        if t.s == "OK" || t.s.starts_with("OK ") {
            return Some(format!("{}: OK {:?} is on the extra line", r.screen(), t.s));
        }
        // Arrows belong over the centre key. The knob is not a key under the screen, so its hint may sit on the extra line when UP or the arrows already hold the centre.
        if arrows(&t.s) {
            return Some(format!("{}: {:?} is on the extra line", r.screen(), t.s));
        }
    }
    None
}

fn airband(r: &mut Radio) {
    r.sim.app_mut().set_vfo(0, 11_895_000);
    r.wait(200);
    r.press(Key::Side(2));
    r.wait(800);
}

#[test]
fn airband_scan_footer_slots() {
    let mut r = Radio::new();
    airband(&mut r);
    let text = r.sim.screen_text();
    assert!(text.contains("Airband"), "{text}");
    assert!(text.contains("OK"), "{text}");
    assert!(text.contains("BACK"), "{text}");
    if let Some(why) = footer_fault(&mut r) {
        panic!("{why}\n{text}");
    }
    std::fs::create_dir_all("/tmp/footer").unwrap();
    save(&r, "/tmp/footer/scan_after.png");
    std::fs::write("/tmp/footer/scan_after.txt", text).unwrap();
}

#[test]
fn more_menu_footer_slots() {
    let mut r = Radio::new();
    r.menu("0");
    r.wait(300);
    let text = r.sim.screen_text();
    assert!(text.contains("Watch and scan"), "{text}");
    assert!(text.contains("OK"), "{text}");
    assert!(text.contains("Move"), "{text}");
    assert!(text.contains("BACK"), "{text}");
    if let Some(why) = footer_fault(&mut r) {
        panic!("{why}\n{text}");
    }
    // OK Open on the left, Move in the centre, BACK Back on the right.
    let texts = r.sim.screen_texts();
    let ok = texts.iter().find(|t| t.y0 >= HINT_BAR_Y && t.s == "OK").expect("OK");
    let mv = texts.iter().find(|t| t.y0 >= HINT_BAR_Y && t.s.contains("Move")).expect("Move");
    let back = texts.iter().find(|t| t.y0 >= HINT_BAR_Y && t.s == "BACK").expect("BACK");
    assert!(ok.x0 < mv.x0 && mv.x0 < back.x0, "order OK {} Move {} BACK {}", ok.x0, mv.x0, back.x0);
    assert!((ok.x0 + ok.x1) / 2 < W / 3, "OK is not over the left key");
    assert!((back.x0 + back.x1) / 2 > 2 * W / 3, "BACK is not over the right key");
    std::fs::create_dir_all("/tmp/footer").unwrap();
    save(&r, "/tmp/footer/menu_after.png");
    std::fs::write("/tmp/footer/menu_after.txt", text).unwrap();
}

#[test]
fn every_screen_footer_uses_the_key_slots() {
    let n = ferrite_app::screens::nav::ALL.len() + 1;
    let mut bad = Vec::new();
    let mut walked = 0usize;
    for i in 0..n {
        let mut r = Radio::new();
        r.sim.jump(i);
        r.wait(400);
        walked += 1;
        if let Some(why) = footer_fault(&mut r) {
            bad.push(why);
        }
    }
    let mut r = Radio::new();
    airband(&mut r);
    walked += 1;
    if let Some(why) = footer_fault(&mut r) {
        bad.push(format!("airband scan: {why}"));
    }
    r.press(Key::Menu);
    r.wait(300);
    walked += 1;
    if let Some(why) = footer_fault(&mut r) {
        bad.push(format!("scan hits: {why}"));
    }

    let mut r = Radio::new();
    r.hold(Key::Digit(1));
    r.wait(400);
    walked += 1;
    if let Some(why) = footer_fault(&mut r) {
        bad.push(format!("band scope: {why}"));
    }

    let mut r = Radio::new();
    r.menu("0");
    r.wait(300);
    walked += 1;
    if let Some(why) = footer_fault(&mut r) {
        bad.push(format!("More menu: {why}"));
    }
    // Each More row, and one level further where OK opens a list.
    for d in 1..=9 {
        let mut r = Radio::new();
        r.menu(&format!("0 {d}"));
        r.wait(300);
        walked += 1;
        if let Some(why) = footer_fault(&mut r) {
            bad.push(format!("More {d}: {why}"));
        }
        r.press(Key::Menu);
        r.wait(300);
        walked += 1;
        if let Some(why) = footer_fault(&mut r) {
            bad.push(format!("More {d} open: {why}"));
        }
    }

    let mut r = Radio::new();
    r.press(Key::Menu);
    r.wait(300);
    walked += 1;
    if let Some(why) = footer_fault(&mut r) {
        bad.push(format!("quick menu: {why}"));
    }

    let mut r = Radio::new();
    r.press(Key::Menu);
    r.wait(200);
    r.press(Key::Digit(9));
    r.wait(200);
    r.press(Key::Menu);
    r.wait(300);
    walked += 1;
    if let Some(why) = footer_fault(&mut r) {
        bad.push(format!("Battery Save picker: {why}"));
    }
    r.knob(1);
    r.wait(200);
    walked += 1;
    if let Some(why) = footer_fault(&mut r) {
        bad.push(format!("Battery Save next choice: {why}"));
    }
    std::fs::create_dir_all("/tmp/footer").unwrap();
    save(&r, "/tmp/footer/battery_save_after.png");
    std::fs::write("/tmp/footer/battery_save_after.txt", r.sim.screen_text()).unwrap();

    eprintln!("walked {walked} screens");
    assert!(bad.is_empty(), "footers that missed the key slots:\n{}", bad.join("\n"));
}
