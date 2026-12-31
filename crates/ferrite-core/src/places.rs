//! Optional location label packs for the activity scanner. Each pack is a short best-effort list
//! from public NOAA, FAA, harbor and repeater directories. Frequencies and tones change. A label
//! names a frequency; it does not mean the station is on the air.
//!
//! The local pack is named Bradley, CA. Its display name is [`BRADLEY_NAME`].

use crate::freq::{mhz, Freq10};

/// Display name of the Bradley, CA pack.
pub const BRADLEY_NAME: &str = "Bradley, CA";

/// Pack ids stored in the scanner prefs. 0 is off. 6 is every pack.
pub const PACK_OFF: u8 = 0;
pub const PACK_ALL: u8 = 6;
pub const PACK_COUNT: u8 = 7;

const SD: &[(Freq10, &str)] = &[
    (mhz(162) + 40_000, "NOAA San Diego"),
    (mhz(156) + 80_000, "Harbor Ch 16"),
    (mhz(157) + 10_000, "USCG Ch 22A"),
    (mhz(156) + 60_000, "Harbor Ch 12"),
    (mhz(156) + 65_000, "Harbor Ch 13"),
    (mhz(156) + 45_000, "Harbor Ch 9"),
    (mhz(134) + 80_000, "SAN ATIS"),
    (mhz(118) + 30_000, "SAN tower"),
    (mhz(123) + 90_000, "SAN ground"),
    (mhz(146) + 73_000, "W6NWG 2m"),
    (mhz(147) + 6_000, "W6SDR 2m"),
    (mhz(147) + 42_000, "WA6BGS 2m"),
    (mhz(447), "W6NWG 70cm"),
    (mhz(445) + 90_000, "WA6BGS 70cm"),
];

const PHX: &[(Freq10, &str)] = &[
    (mhz(162) + 55_000, "NOAA Phoenix"),
    (mhz(127) + 57_500, "PHX ATIS"),
    (mhz(118) + 70_000, "PHX twr 8/26"),
    (mhz(120) + 90_000, "PHX twr 7s"),
    (mhz(119) + 75_000, "PHX gnd N"),
    (mhz(132) + 55_000, "PHX gnd S"),
    (mhz(118) + 10_000, "PHX clear"),
    (mhz(146) + 64_000, "W7ARA 2m"),
    (mhz(147) + 24_000, "W7ARA Shaw"),
    (mhz(146) + 94_000, "W7EX 2m"),
    (mhz(146) + 80_000, "KE7EJF 2m"),
];

/// Best-effort public frequencies that reach Bradley, CA. Labels use callsigns and service names only.
const BRADLEY: &[(Freq10, &str)] = &[
    (mhz(162) + 55_000, "NOAA 162.550"),
    (mhz(162) + 45_000, "NOAA marine"),
    (mhz(162) + 52_500, "NOAA 162.525"),
    (mhz(123), "PRB CTAF"),
    (mhz(120) + 12_500, "PRB ASOS"),
    (mhz(122) + 40_000, "PRB radio"),
    (mhz(122) + 90_000, "KIC CTAF"),
    (mhz(120) + 80_000, "KIC AWOS"),
    (mhz(128) + 70_000, "ZOA 128.7"),
    (mhz(146) + 73_000, "W6FM 2m"),
    (mhz(145) + 37_000, "N6SPD 2m"),
    (mhz(146) + 98_000, "KK6ATA 2m"),
    (mhz(146) + 88_000, "KB6TAZ 2m"),
    (mhz(147) + 21_000, "W6DXW 2m"),
    (mhz(146) + 67_000, "W6SLO 2m"),
    (mhz(146) + 80_000, "W6SLO 146.8"),
    (mhz(146) + 83_500, "W6SLO 146.835"),
    (mhz(441) + 30_000, "W6ECE 70cm"),
    (mhz(441) + 65_000, "N6SPD 70cm"),
    (mhz(442) + 67_500, "W6RR 70cm"),
    (mhz(444) + 10_000, "W6SLO 70cm"),
    (mhz(444) + 52_500, "W6FM 70cm"),
    (mhz(151) + 25_000, "BEU 151.250"),
    (mhz(154) + 2_500, "Sheriff 154.025"),
    (mhz(154) + 77_000, "Sheriff 154.770"),
    (mhz(154) + 28_000, "VFIRE21"),
    (mhz(154) + 38_500, "Fire 154.385"),
    (mhz(154) + 96_500, "Fire 154.965"),
    (mhz(155) + 62_500, "Fire 155.625"),
    (mhz(460) + 15_000, "Sheriff 460.150"),
];


const MORGAN: &[(Freq10, &str)] = &[
    (mhz(162) + 40_000, "NOAA Bay"),
    (mhz(162) + 55_000, "NOAA SJ/Mtry"),
    (mhz(162) + 45_000, "NOAA marine"),
    (mhz(126) + 95_000, "SJC ATIS"),
    (mhz(124), "SJC tower"),
    (mhz(121) + 70_000, "SJC ground"),
    (mhz(147) + 33_000, "K7DAA 2m"),
    (mhz(147) + 82_500, "W6GGF 2m"),
    (mhz(147) + 30_000, "KJ6VRC 2m"),
    (mhz(440) + 57_500, "KA6ZRJ 70cm"),
    (mhz(442) + 97_500, "K7DAA 70cm"),
];

/// Name shown in the pack picker.
pub fn pack_name(pack: u8) -> &'static str {
    match pack {
        1 => "San Diego",
        2 => "Phoenix",
        3 if preset_present(3) => BRADLEY_NAME,
        5 => "Morgan Hill",
        6 => "All packs",
        _ => "Labels off",
    }
}

/// Built-in pack `pack` is in this build. Pack 3 is Bradley, CA. Pack 4 is not in this tree.
pub fn preset_present(pack: u8) -> bool {
    match pack {
        1 | 2 | 5 => true,
        3 => true,
        4 => false,
        _ => false,
    }
}

/// Radius used by Auto, metres. A fix inside this circle can select the pack.
pub fn pack_radius(pack: u8) -> u32 {
    match pack {
        1 => 45_000,
        2 => 40_000,
        3 => 55_000,
        4 => 20_000,
        5 => 25_000,
        _ => 0,
    }
}

/// Rows of a built-in pack, for copying into a user location.
pub fn pack_rows(pack: u8) -> &'static [(Freq10, &'static str)] {
    match pack {
        1 => SD,
        2 => PHX,
        3 if preset_present(3) => BRADLEY,
        5 => MORGAN,
        _ => &[],
    }
}

/// Pack centers, degrees × 1e7. Public area centers only.
pub fn pack_center(pack: u8) -> Option<(i32, i32)> {
    match pack {
        1 => Some((327_200_000, -1_171_700_000)),
        2 => Some((334_500_000, -1_120_700_000)),
        5 => Some((371_300_000, -1_216_500_000)),
        _ => None,
    }
}

/// Nearest of packs 1–5: pack id, metres, true bearing in degrees.
pub fn nearest_pack(lat: i32, lon: i32) -> (u8, u32, u16) {
    let mut best = (1u8, u32::MAX, 0u16);
    for pack in 1..=5 {
        if !preset_present(pack) {
            continue;
        }
        let Some((plat, plon)) = pack_center(pack) else { continue };
        let (m, brg) = dist_bearing(lat, lon, plat, plon);
        if m < best.1 {
            best = (pack, m, brg);
        }
    }
    best
}

/// Coarse outline for a pack, latitude and longitude in hundredths of a degree. No labels.
pub fn outline(pack: u8) -> &'static [(i16, i16)] {
    match pack {
        1 => &SD_LINE,
        2 => &PHX_LINE,
        5 => &MORGAN_LINE,
        _ => &[],
    }
}

/// Flat-earth metres and true bearing. Fine for a few hundred kilometres.
pub fn dist_bearing(lat1: i32, lon1: i32, lat2: i32, lon2: i32) -> (u32, u16) {
    let dlat = (lat2 - lat1) as i64;
    let dlon = (lon2 - lon1) as i64;
    // cos(lat) ≈ 1 - lat^2/2 with lat in radians; latitude is degrees × 1e7.
    let lat = lat1 as i64;
    // 572_957_795 is 1e7 × 180/π, so lat / that is latitude in radians.
    let scale = 572_957_795i64;
    let cos_milli = 1000 - (lat * lat) / (2 * scale * scale / 1000);
    let cos_milli = cos_milli.clamp(200, 1000);
    let dy = dlat;
    let dx = dlon * cos_milli / 1000;
    let d = isqrt((dx * dx + dy * dy) as u64);
    let metres = (d * 111_195 / 10_000_000) as u32;
    (metres, bearing_deg(dx, dy))
}

fn isqrt(n: u64) -> u64 {
    if n == 0 {
        return 0;
    }
    let mut x = n;
    let mut y = x.div_ceil(2);
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

fn bearing_deg(dx: i64, dy: i64) -> u16 {
    if dx == 0 && dy == 0 {
        return 0;
    }
    // atan approximation, 0 north, clockwise.
    let ax = dx.unsigned_abs();
    let ay = dy.unsigned_abs();
    let (num, den) = if ax < ay { (ax, ay) } else { (ay, ax) };
    let a = num.checked_mul(45).and_then(|n| n.checked_div(den)).unwrap_or(0) as u16;
    let deg = if ax < ay { a } else { 90 - a };
    match (dx >= 0, dy >= 0) {
        (true, true) => deg,
        (true, false) => 180 - deg,
        (false, false) => 180 + deg,
        (false, true) => 360 - deg,
    }
}

// Coarse bay, valley and coast sketches. Points are 1e-4 degrees. They are not survey outlines.
const SD_LINE: [(i16, i16); 8] = [
    (3264, -11727),
    (3270, -11724),
    (3276, -11720),
    (3272, -11716),
    (3266, -11714),
    (3260, -11718),
    (3258, -11724),
    (3264, -11727),
];
const PHX_LINE: [(i16, i16); 5] = [
    (3330, -11230),
    (3360, -11230),
    (3360, -11180),
    (3330, -11180),
    (3330, -11230),
];
const MORGAN_LINE: [(i16, i16); 5] = [
    (3705, -12175),
    (3720, -12175),
    (3720, -12155),
    (3705, -12155),
    (3705, -12175),
];

/// A pack label for `f`, or none when labels are off or the frequency is not in the chosen pack.
pub fn label(pack: u8, f: Freq10) -> Option<&'static str> {
    match pack {
        1 => find(SD, f),
        2 => find(PHX, f),
        3 if preset_present(3) => find(BRADLEY, f),
        5 => find(MORGAN, f),
        6 => find(SD, f)
            .or_else(|| find(PHX, f))
            .or_else(|| if preset_present(3) { find(BRADLEY, f) } else { None })
            .or_else(|| find(MORGAN, f)),
        _ => None,
    }
}

/// A label ready to draw: a user label, a preset label, or the band-plan name.
pub struct Shown {
    buf: [u8; 20],
    n: u8,
    preset: Option<&'static str>,
}

impl Shown {
    pub fn as_bytes(&self) -> &[u8] {
        match self.preset {
            Some(s) => s.as_bytes(),
            None => &self.buf[..self.n as usize],
        }
    }
}

/// Pack label when one applies, otherwise the generic band-plan label.
pub fn shown(pack: u8, f: Freq10) -> Shown {
    if let Some(t) = crate::spots::label(pack, f) {
        let mut buf = [0u8; 20];
        let b = t.as_bytes();
        let n = b.len().min(20);
        buf[..n].copy_from_slice(&b[..n]);
        return Shown { buf, n: n as u8, preset: None };
    }
    Shown { buf: [0; 20], n: 0, preset: Some(crate::bandplan::label(f)) }
}

fn find(list: &'static [(Freq10, &'static str)], f: Freq10) -> Option<&'static str> {
    list.iter().find(|(hz, _)| f.abs_diff(*hz) <= 250).map(|(_, s)| *s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_name_their_public_frequencies() {
        assert_eq!(label(1, mhz(162) + 40_000), Some("NOAA San Diego"));
        assert_eq!(label(1, mhz(157) + 10_000), Some("USCG Ch 22A"));
        assert_eq!(label(2, mhz(127) + 57_500), Some("PHX ATIS"));
        assert_eq!(label(2, mhz(118) + 70_000), Some("PHX twr 8/26"));
        assert_eq!(pack_name(3), "Bradley, CA");
        assert_eq!(label(3, mhz(123)), Some("PRB CTAF"));
        assert_eq!(label(3, mhz(120) + 12_500), Some("PRB ASOS"));
        assert_eq!(label(3, mhz(146) + 73_000), Some("W6FM 2m"));
        assert_eq!(label(3, mhz(154) + 2_500), Some("Sheriff 154.025"));
        assert_eq!(label(3, mhz(460) + 15_000), Some("Sheriff 460.150"));
        assert_eq!(label(4, mhz(119) + 87_500), None);
        assert_eq!(label(5, mhz(124)), Some("SJC tower"));
        assert_eq!(label(0, mhz(162) + 40_000), None);
        assert_eq!(shown(0, mhz(146) + 52_000).as_bytes(), b"2m calling");
        assert_eq!(label(6, mhz(118) + 30_000), Some("SAN tower"));
        let (pack, _, _) = nearest_pack(327_200_000, -1_171_700_000);
        assert_eq!(pack, 1);
    }

    #[test]
    fn bradley_name_is_the_local_pack() {
        assert_eq!(BRADLEY_NAME, "Bradley, CA");
    }

    #[test]
    fn personal_packs_follow_the_build() {
        assert!(preset_present(3));
        assert!(!preset_present(4));
        assert!(preset_present(1) && preset_present(2) && preset_present(5));
    }
}
