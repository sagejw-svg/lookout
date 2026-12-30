//! Help under a setting picker's list: what the highlighted choice does. Battery Save's timings come from
//! [`ferrite_core::rxsleep`], so the words stay with the cycle the radio actually runs.

use crate::slot::Item;
use ferrite_core::rxsleep::{self, Level};
use ferrite_ui::text::Buf;
use ufmt::uwrite;

/// The standing note under every Battery Save choice.
pub const BSAVE_NOTE: &str = "Key or signal: fully on 10 s,\nthen 300/300 ms for 30 min.\nScans, decoders, TX stay on.";

/// Fill `b` with the help for choice `i` of `item`. Empty when that choice needs none.
pub fn choice(item: Item, i: i32, b: &mut Buf<192>) {
    b.clear();
    match item {
        Item::BatterySave => battery(i, b),
        Item::Watch => b.set(match i {
            0 => b"One slot only. The other slots stay quiet.",
            1 => b"Listens on A and B. The open slot takes the speaker.",
            _ => b"Listens on A, B and C. The open slot takes the speaker.",
        }),
        Item::Squelch if i == 0 => b.set(b"Global: this slot uses the radio's squelch."),
        Item::Squelch if i == 1 => b.set(b"Level 0: audio stays open. Hears weak signals and noise."),
        Item::Squelch => {
            let _ = uwrite!(b, "Level {}: opens only above that much signal.", i - 1);
        }
        Item::Power => b.set(match i {
            0 => b"Low power. Shorter range, less drain and heat.",
            1 => b"Mid power. Between Low and High.",
            _ => b"High power. Longest range, most drain and heat.",
        }),
        Item::Mode => b.set(match i {
            0 => b"FM, 25 kHz. The usual channel width.",
            1 => b"NFM, 12.5 kHz. Narrow channels.",
            2 => b"AM. Receive only.",
            3 => b"NAM, 8.33 kHz. Narrow AM for airband.",
            _ => b"WFM. Broadcast FM receive.",
        }),
        Item::Offset => b.set(match i {
            0 => b"Simplex: transmit on the receive frequency.",
            1 => b"Plus: transmit above the receive frequency.",
            2 => b"Minus: transmit below the receive frequency.",
            _ => b"Split: OK sets a separate transmit frequency.",
        }),
        Item::Step => b.set(b"How far one knob step or one Up/Down moves the VFO."),
        Item::BusyLock => b.set(if i == 0 { b"Transmit even if the channel is busy." } else { b"Refuse transmit while the channel is busy." }),
        Item::Reverse => b.set(if i == 0 { b"Listen on the receive frequency." } else { b"Listen on the repeater input, transmit on the output." }),
        Item::RxTone if i == 0 => b.set(b"Off: any carrier opens squelch."),
        Item::RxTone => b.set(b"Squelch opens only for this tone."),
        Item::Tones if i == 0 => b.set(b"Off: transmit with no tone."),
        Item::Tones => b.set(b"This tone is sent with transmit."),
        _ => {}
    }
}

fn battery(i: i32, b: &mut Buf<192>) {
    let level = match i {
        1 => Level::L1,
        2 => Level::L2,
        3 => Level::L3,
        _ => Level::Off,
    };
    match rxsleep::timing(level) {
        None => b.set(b"Receiver always on. Best reaction, most drain."),
        Some((on, off)) => {
            b.push(b"Wakes ");
            tenths(on, b);
            b.push(b" s, sleeps ");
            tenths(off, b);
            b.push(b" s.");
            if level == Level::L1 {
                b.push(b" May miss up to ");
                tenths(off, b);
                b.push(b" s.");
            } else if level == Level::L3 {
                b.push(b" About 9 mA vs 49 mA per receiver; may miss up to ");
                tenths(off, b);
                b.push(b" s or short bursts.");
            }
        }
    }
}

/// Milliseconds as seconds with the digits the cycle uses: 300 -> 0.3, 180 -> 0.18.
fn tenths(ms: u32, b: &mut Buf<192>) {
    let _ = uwrite!(b, "{}.", ms / 1000);
    let frac = ms % 1000;
    if frac % 100 == 0 {
        let _ = uwrite!(b, "{}", frac / 100);
    } else {
        let _ = uwrite!(b, "{}{}", frac / 100, (frac / 10) % 10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;

    fn text(item: Item, i: i32) -> std::string::String {
        let mut b = Buf::<192>::new();
        choice(item, i, &mut b);
        std::string::String::from_utf8(b.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn battery_save_help_matches_the_cycle() {
        assert_eq!(text(Item::BatterySave, 0), "Receiver always on. Best reaction, most drain.");
        assert_eq!(text(Item::BatterySave, 1), "Wakes 0.3 s, sleeps 0.5 s. May miss up to 0.5 s.");
        assert_eq!(text(Item::BatterySave, 2), "Wakes 0.18 s, sleeps 0.7 s.");
        assert_eq!(
            text(Item::BatterySave, 3),
            "Wakes 0.18 s, sleeps 0.8 s. About 9 mA vs 49 mA per receiver; may miss up to 0.8 s or short bursts."
        );
        assert!(BSAVE_NOTE.contains("10 s") && BSAVE_NOTE.contains("30 min"));
    }
}
