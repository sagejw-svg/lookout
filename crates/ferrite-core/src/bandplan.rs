//! US band-plan labels for the activity scanner. Labels name the service a frequency sits in.
//! They do not decode the traffic. Public-safety, marine, airband, FRS/GMRS and MURS hits are
//! receive-only activity: this radio cannot decode P25, trunking, Wi-Fi or Bluetooth.

use crate::freq::{mhz, Freq10};

/// A short label for the scanner screen (fits the 240 px line).
pub fn label(f: Freq10) -> &'static str {
    if let Some(s) = exact(f) {
        return s;
    }
    if in_range(f, 108, 0, 118, 0) {
        return "Air nav";
    }
    if in_range(f, 118, 0, 137, 0) {
        return "Airband";
    }
    if in_range(f, 144, 0, 148, 0) {
        return ham_2m(f);
    }
    if in_range(f, 222, 0, 225, 0) {
        return "Ham 1.25m";
    }
    if in_range(f, 420, 0, 450, 0) {
        return ham_70cm(f);
    }
    if in_range(f, 50, 0, 54, 0) {
        return "Ham 6m";
    }
    if marine(f) {
        return "Marine VHF";
    }
    if in_range(f, 462, 550, 462, 726) || in_range(f, 467, 550, 467, 726) {
        return "FRS/GMRS";
    }
    if murs(f) {
        return "MURS";
    }
    if noaa(f) {
        return "NOAA weather";
    }
    if public_safety(f) {
        return "Public safety";
    }
    if in_range(f, 769, 0, 775, 0) || in_range(f, 799, 0, 806, 0) || in_range(f, 806, 0, 824, 0) || in_range(f, 851, 0, 869, 0) {
        return "700/800 activity";
    }
    "Unlisted"
}

/// True when the BK4829 should use AM (airband). Everything else in the scan is FM.
pub fn am(f: Freq10) -> bool {
    in_range(f, 108, 0, 137, 0)
}

fn exact(f: Freq10) -> Option<&'static str> {
    const NAMED: &[(Freq10, &str)] = &[
        (mhz(146) + 52_000, "2m calling"),
        (mhz(144) + 20_000, "2m SSB call"),
        (mhz(144) + 39_000, "2m APRS"),
        (mhz(446), "70cm calling"),
        (mhz(432) + 10_000, "70cm SSB call"),
        (mhz(156) + 80_000, "Marine Ch 16"),
        (mhz(156) + 45_000, "Marine Ch 9"),
        (mhz(121) + 50_000, "Air emergency"),
        (mhz(162) + 40_000, "NOAA WX1"),
        (mhz(162) + 42_500, "NOAA WX2"),
        (mhz(162) + 45_000, "NOAA WX3"),
        (mhz(162) + 47_500, "NOAA WX4"),
        (mhz(162) + 50_000, "NOAA WX5"),
        (mhz(162) + 52_500, "NOAA WX6"),
        (mhz(162) + 55_000, "NOAA WX7"),
    ];
    NAMED.iter().find(|(hz, _)| close(f, *hz)).map(|(_, s)| *s)
}

fn ham_2m(f: Freq10) -> &'static str {
    // Common US FM plan: simplex windows and the usual repeater output blocks.
    if in_range(f, 146, 400, 146, 600) || in_range(f, 147, 420, 147, 600) {
        "2m simplex"
    } else if in_range(f, 145, 110, 145, 500) || in_range(f, 146, 610, 146, 980) || in_range(f, 147, 0, 147, 400) {
        "2m rpt out"
    } else if in_range(f, 144, 510, 144, 900) || in_range(f, 146, 10, 146, 400) || in_range(f, 147, 600, 148, 0) {
        "2m rpt in"
    } else if f < mhz(144) + 30_000 {
        "2m weak sig"
    } else {
        "Ham 2m"
    }
}

fn ham_70cm(f: Freq10) -> &'static str {
    if in_range(f, 446, 0, 446, 200) {
        "70cm simplex"
    } else if in_range(f, 440, 0, 445, 0) || in_range(f, 447, 0, 450, 0) {
        "70cm rpt"
    } else if f < mhz(432) {
        "70cm weak sig"
    } else {
        "Ham 70cm"
    }
}

fn marine(f: Freq10) -> bool {
    in_range(f, 156, 0, 157, 450) || in_range(f, 161, 975, 162, 26)
}

/// Listen dark plays a real hit. FM broadcast, 88.0 up to the 108.0 MHz air edge, stays quiet.
pub fn listen_dark_ok(f: Freq10) -> bool {
    !(f >= mhz(88) && f < mhz(108))
}

fn murs(f: Freq10) -> bool {
    const M: [Freq10; 5] = [mhz(151) + 82_000, mhz(151) + 88_000, mhz(151) + 94_000, mhz(154) + 57_000, mhz(154) + 60_000];
    M.iter().any(|&m| close(f, m))
}

fn noaa(f: Freq10) -> bool {
    (0..7).any(|i| close(f, mhz(162) + 40_000 + i * 2_500))
}

fn public_safety(f: Freq10) -> bool {
    // Activity labels only. Encrypted and digital public-safety systems are not decoded.
    (in_range(f, 150, 800, 156, 0) || in_range(f, 158, 700, 162, 0) || in_range(f, 453, 0, 454, 0) || in_range(f, 458, 0, 460, 0) || in_range(f, 460, 0, 462, 0) || in_range(f, 465, 0, 470, 0))
        && !marine(f)
        && !noaa(f)
        && !murs(f)
}

fn in_range(f: Freq10, lo_mhz: u32, lo_khz: u32, hi_mhz: u32, hi_khz: u32) -> bool {
    let lo = mhz(lo_mhz) + lo_khz * 100;
    let hi = mhz(hi_mhz) + hi_khz * 100;
    f >= lo && f < hi
}

fn close(a: Freq10, b: Freq10) -> bool {
    a.abs_diff(b) <= 250 // 2.5 kHz
}

/// National simplex segments where a VFO transmit must stay on the receive frequency unless the
/// user sets a shift on that frequency. A carried repeater offset is dropped when the VFO lands here.
/// Ranges are the calling and simplex windows named for the v10.1 transmit fix, in 10 Hz units.
pub fn simplex_segment(f: Freq10) -> bool {
    let khz = |mhz: u32, k: u32| crate::freq::mhz(mhz) + k * 100;
    (khz(146, 400)..=khz(146, 595)).contains(&f)
        || (khz(147, 420)..=khz(147, 570)).contains(&f)
        || (khz(223, 400)..=khz(223, 520)).contains(&f)
        || (khz(445, 900)..=khz(446, 200)).contains(&f)
        || f == khz(446, 500)
        || f == khz(52, 525)
        || f == khz(52, 540)
}

/// True when `f` is inside a US amateur band this firmware allows for transmit.
pub fn us_amateur_tx(f: Freq10) -> bool {
    crate::txplan::hf(crate::txplan::Region::Us)
        .iter()
        .chain(crate::txplan::bands(crate::txplan::Region::Us))
        .any(|b| (b.lo..b.hi).contains(&f))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_called_out_services() {
        assert_eq!(label(mhz(146) + 52_000), "2m calling");
        assert_eq!(label(mhz(146) + 94_000), "2m rpt out");
        assert_eq!(label(mhz(147) + 12_000), "2m rpt out");
        assert_eq!(label(mhz(147) + 80_000), "2m rpt in");
        assert_eq!(label(mhz(147) + 48_000), "2m simplex");
        assert_eq!(label(mhz(156) + 80_000), "Marine Ch 16");
        assert_eq!(label(mhz(162) + 55_000), "NOAA WX7");
        assert_eq!(label(mhz(462) + 56_250), "FRS/GMRS");
        assert_eq!(label(mhz(151) + 82_000), "MURS");
        assert_eq!(label(mhz(121) + 50_000), "Air emergency");
        assert_eq!(label(mhz(124) + 85_000), "Airband");
        assert_eq!(label(mhz(155) + 25_000), "Public safety");
        assert_eq!(label(mhz(446)), "70cm calling");
        assert!(am(mhz(118) + 30_000));
        assert!(!am(mhz(146) + 52_000));
    }

    #[test]
    fn tx_lock_is_us_amateur_only() {
        assert!(us_amateur_tx(mhz(146) + 52_000));
        assert!(us_amateur_tx(mhz(446)));
        assert!(us_amateur_tx(mhz(52) + 52_500));
        assert!(!us_amateur_tx(mhz(156) + 80_000));
        assert!(!us_amateur_tx(mhz(162) + 40_000));
        assert!(!us_amateur_tx(mhz(462) + 56_250));
        assert!(!us_amateur_tx(mhz(121) + 50_000));
        assert!(!us_amateur_tx(mhz(155)));
    }

    #[test]
    fn simplex_segments_cover_the_calling_windows() {
        assert!(simplex_segment(mhz(146) + 52_000));
        assert!(simplex_segment(mhz(146) + 40_000));
        assert!(simplex_segment(mhz(146) + 59_500));
        assert!(!simplex_segment(mhz(146) + 59_600));
        assert!(simplex_segment(mhz(147) + 42_000));
        assert!(simplex_segment(mhz(147) + 57_000));
        assert!(!simplex_segment(mhz(147) + 12_000));
        assert!(simplex_segment(mhz(223) + 50_000));
        assert!(!simplex_segment(mhz(223) + 52_100));
        assert!(simplex_segment(mhz(446)));
        assert!(simplex_segment(mhz(446) + 50_000));
        assert!(!simplex_segment(mhz(445) + 89_900));
        assert!(simplex_segment(mhz(52) + 52_500));
        assert!(simplex_segment(mhz(52) + 54_000));
        assert!(!simplex_segment(mhz(52) + 52_000));
    }

    #[test]
    fn listen_dark_plays_real_hits_and_not_fm_broadcast() {
        assert!(listen_dark_ok(mhz(146) + 52_000));
        assert!(listen_dark_ok(mhz(156) + 80_000));
        assert!(listen_dark_ok(mhz(121) + 50_000));
        assert!(listen_dark_ok(mhz(108)));
        assert!(listen_dark_ok(mhz(162) + 40_000));
        assert!(listen_dark_ok(mhz(462) + 56_250));
        assert!(!listen_dark_ok(mhz(88)));
        assert!(!listen_dark_ok(mhz(98) + 10_000));
        assert!(!listen_dark_ok(mhz(107) + 90_000));
    }
}
