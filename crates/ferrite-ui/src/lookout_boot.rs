//! Lookout's boot screen. Procedural: a wordmark, the build line, the callsign, a radar sweep and a
//! waterfall. The owner card and the user's boot picture stay on Ferrite's own path.

use crate::boot::{shows_card, BootInfo};
use crate::fonts::{BODY, BODY_B, TITLE};
use crate::gfx::{Gfx, AMBER, BG, GREEN, SUB};
use crate::panel::{Panel, H, W};
use crate::text::Buf;
use ufmt::uwrite;

const DIM: u16 = SUB;
const PHOS: u16 = GREEN;

/// Draw the Lookout boot screen `t` ms into the boot. Owner card falls back to Ferrite's screen.
/// This paints the whole screen once. Later animation frames use [`advance`].
pub fn draw(lcd: &mut impl Panel, info: &BootInfo, t: u32, build: &[u8]) {
    if shows_card(info) {
        crate::boot::draw_at(lcd, info, t);
        return;
    }
    lcd.fill(0, 0, W, H, BG);
    let mark = b"LOOKOUT";
    let mw = crate::gfx::text4_width(mark, &TITLE);
    lcd.text4((W - mw) / 2, 36, mark, &TITLE, PHOS, BG);
    lcd.text4(16, 58, build, &BODY_B, AMBER, BG);
    lcd.text4(16, 76, b"Unofficial build from Ferrite", &BODY, DIM, BG);
    let call = info.callsign.unwrap_or(b"NO CALL SET");
    lcd.text4(16, 94, call, &BODY_B, GREEN, BG);
    radar(lcd, t);
    waterfall(lcd, t);
}

/// Next animation frame. The wordmark stays put. Only the sweep, the blips, and the waterfall change.
/// No full-screen clear: a clear between frames blanks the panel while the next frame is written.
pub fn advance(lcd: &mut impl Panel, info: &BootInfo, prev: u32, t: u32) {
    if shows_card(info) {
        return;
    }
    let (cx, cy, r) = (W / 2, 188, 62);
    beam(lcd, cx, cy, r, (prev / 8) % 360, BG);
    erase_blips(lcd, cx, cy, prev);
    radar_marks(lcd, cx, cy, r);
    beam(lcd, cx, cy, r, (t / 8) % 360, PHOS);
    blips(lcd, cx, cy, t);
    waterfall(lcd, t);
}

fn radar(lcd: &mut impl Panel, t: u32) {
    let (cx, cy, r) = (W / 2, 188, 62);
    radar_marks(lcd, cx, cy, r);
    beam(lcd, cx, cy, r, (t / 8) % 360, PHOS);
    blips(lcd, cx, cy, t);
}

fn radar_marks(lcd: &mut impl Panel, cx: i32, cy: i32, r: i32) {
    ring(lcd, cx, cy, r, DIM);
    ring(lcd, cx, cy, r / 2, DIM);
    lcd.fill(cx - r, cy, r * 2, 1, DIM);
    lcd.fill(cx, cy - r, 1, r * 2, DIM);
}

fn blips(lcd: &mut impl Panel, cx: i32, cy: i32, t: u32) {
    blip(lcd, cx, cy, 28, 40, t, 0);
    blip(lcd, cx, cy, 44, 200, t, 700);
    blip(lcd, cx, cy, 18, 310, t, 1200);
}

fn erase_blips(lcd: &mut impl Panel, cx: i32, cy: i32, t: u32) {
    erase_blip(lcd, cx, cy, 28, 40, t, 0);
    erase_blip(lcd, cx, cy, 44, 200, t, 700);
    erase_blip(lcd, cx, cy, 18, 310, t, 1200);
}

fn erase_blip(lcd: &mut impl Panel, cx: i32, cy: i32, dist: i32, at: u32, t: u32, phase: u32) {
    if t.wrapping_add(phase) % 1800 > 900 {
        return;
    }
    let (sn, cs) = sincos(at);
    let x = cx + cs * dist / 256;
    let y = cy - sn * dist / 256;
    lcd.fill(x - 1, y - 1, 3, 3, BG);
}

fn ring(lcd: &mut impl Panel, cx: i32, cy: i32, r: i32, c: u16) {
    let mut x = 0;
    let mut y = r;
    let mut d = 1 - r;
    while x <= y {
        plot(lcd, cx + x, cy + y, c);
        plot(lcd, cx - x, cy + y, c);
        plot(lcd, cx + x, cy - y, c);
        plot(lcd, cx - x, cy - y, c);
        plot(lcd, cx + y, cy + x, c);
        plot(lcd, cx - y, cy + x, c);
        plot(lcd, cx + y, cy - x, c);
        plot(lcd, cx - y, cy - x, c);
        x += 1;
        if d < 0 {
            d += 2 * x + 1;
        } else {
            y -= 1;
            d += 2 * (x - y) + 1;
        }
    }
}

fn beam(lcd: &mut impl Panel, cx: i32, cy: i32, r: i32, deg: u32, c: u16) {
    let (sn, cs) = sincos(deg);
    for i in 0..r {
        let x = cx + cs * i / 256;
        let y = cy - sn * i / 256;
        plot(lcd, x, y, c);
    }
}

fn blip(lcd: &mut impl Panel, cx: i32, cy: i32, dist: i32, at: u32, t: u32, phase: u32) {
    let age = t.wrapping_add(phase) % 1800;
    if age > 900 {
        return;
    }
    let (sn, cs) = sincos(at);
    let x = cx + cs * dist / 256;
    let y = cy - sn * dist / 256;
    let c = if age < 300 { AMBER } else { DIM };
    lcd.fill(x - 1, y - 1, 3, 3, c);
}

/// One window for the whole strip, then one full-width row at a time. The panel fills that window
/// row by row, the same path a text line uses. A 4×1 window per cell left the bottom strip as
/// overlapping blocks on the radio: the simulator does not care about the window, and the panel does.
fn waterfall(lcd: &mut impl Panel, t: u32) {
    let top = H - 36;
    let bg = crate::theme::map(BG);
    let dim = crate::theme::map(DIM);
    let phos = crate::theme::map(PHOS);
    let mut row = [0u16; W as usize];
    lcd.window(0, top, W - 1, top + 27);
    for y in 0..28 {
        for x in 0..W {
            let n = ((x as u32).wrapping_mul(13) ^ (y as u32).wrapping_mul(7) ^ (t / 40)) % 9;
            row[x as usize] = if n > 6 { phos } else if n > 3 { dim } else { bg };
        }
        lcd.push_buf(&row);
    }
}

fn plot(lcd: &mut impl Panel, x: i32, y: i32, c: u16) {
    if x >= 0 && y >= 0 && x < W && y < H {
        lcd.fill(x, y, 1, 1, c);
    }
}

/// sin and cos of `deg`, scaled by 256. A 16-step table, interpolated.
fn sincos(deg: u32) -> (i32, i32) {
    const S: [i16; 17] = [0, 25, 50, 74, 98, 121, 142, 162, 181, 198, 213, 226, 237, 245, 251, 255, 256];
    let d = deg % 360;
    let q = d / 90;
    let a = d % 90;
    let i = (a / 6) as usize;
    let f = (a % 6) as i32;
    let s0 = S[i] as i32;
    let s1 = S[i + 1] as i32;
    let s = s0 + (s1 - s0) * f / 6;
    let c0 = S[15 - i] as i32;
    let c1 = S[14 - i] as i32;
    let c = c0 + (c1 - c0) * f / 6;
    match q {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// Build line for this image: Lookout v10.2.1 and the Ferrite base.
/// The bold 12 px face advances 7 px. `BRINGUP (safe)` ran past the 240 px panel, so the safe image says `BRINGUP`.
pub fn build_line(tx: bool, bringup: bool) -> Buf<40> {
    let mut b = Buf::<40>::new();
    let kind = if bringup { "BRINGUP" } else if tx { "TX" } else { "RX" };
    let _ = uwrite!(b, "v10.2.1 · {} · Ferrite {}", kind, crate_version());
    b
}

fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
