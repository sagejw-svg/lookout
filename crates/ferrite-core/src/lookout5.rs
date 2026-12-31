//! Lookout v5 receive-only tools: RDS survey rows, HD sideband hint, drive-around estimate, bearings.
//! None of this keys the transmitter.

use crate::freq::{mhz, Freq10};
use crate::sigint::Event;

/// Survey stations kept in RAM. The ring keeps PS, PI, PTY and the first radio-text bytes.
/// The walk continues after this many; the list just stops growing.
/// Bring-up keeps 16 so the image fits. The TX image keeps 24.
#[cfg(feature = "bench")]
pub const STATION_CAP: usize = 16;
#[cfg(not(feature = "bench"))]
pub const STATION_CAP: usize = 24;
/// Drive-around readings kept for the live estimate. Sixteen keeps the bring-up image's stack check in margin.
pub const READ_CAP: usize = 16;
/// Bearings kept for the intersection.
pub const BEAR_CAP: usize = 6;

/// Meshtastic LongFast, the US default. Inside the BK4829 receive range; the analog path is untested.
pub const LORA_FREQ: Freq10 = mhz(906) + 87_500;

/// US Meshtastic preset defaults, then MeshCore's 910.525. Activity only: the watch does not decode.
pub const LORA_PRESETS: [(&str, Freq10); 11] = [
    ("LongFast", mhz(906) + 87_500),
    ("LongTurbo", mhz(908) + 75_000),
    ("LongMod", mhz(902) + 68_750),
    ("LongSlow", mhz(905) + 31_250),
    ("MediumFast", mhz(913) + 12_500),
    ("MediumSlow", mhz(914) + 87_500),
    ("MediumTurbo", mhz(925) + 25_000),
    ("ShortFast", mhz(918) + 87_500),
    ("ShortSlow", mhz(920) + 62_500),
    ("ShortTurbo", mhz(926) + 75_000),
    ("MeshCore", mhz(910) + 52_500),
];

/// The preset the LoRa watch is on. Out of range falls back to LongFast.
pub fn lora_preset(sel: u8) -> (&'static str, Freq10) {
    LORA_PRESETS[sel as usize % LORA_PRESETS.len()]
}
/// Marine DSC calling channel.
pub const DSC_FREQ: Freq10 = mhz(156) + 52_500;

/// One broadcast station from the survey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Station {
    /// 10 kHz units, as the SI4732 reports FM.
    pub freq: u16,
    pub ps: [u8; 8],
    /// First 18 characters of the RDS radio text. 18 keeps `Station` at 40 bytes.
    pub rt: [u8; 18],
    pub pi: u16,
    pub pty: u8,
    pub rssi: u8,
    /// Sideband hint only. See [`hd_likely`].
    pub hd: bool,
    pub gps: bool,
    pub lat: i32,
    pub lon: i32,
}

impl Station {
    pub const EMPTY: Station = Station {
        freq: 0,
        ps: [b' '; 8],
        rt: [0; 18],
        pi: 0,
        pty: 0,
        rssi: 0,
        hd: false,
        gps: false,
        lat: 0,
        lon: 0,
    };
}

/// One RSSI sample with the fix where it was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub lat: i32,
    pub lon: i32,
    pub rssi: i16,
}

/// One Yagi bearing: heading in degrees, peak RSSI, and the fix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bearing {
    pub deg: u16,
    pub rssi: i16,
    pub lat: i32,
    pub lon: i32,
}

/// RAM kept across the v5 pages. Lives on the App so each radio has its own copy.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub stations: [Station; STATION_CAP],
    pub station_n: u8,
    pub reads: [Reading; READ_CAP],
    pub read_n: u8,
    pub bears: [Bearing; BEAR_CAP],
    pub bear_n: u8,
    pub tri_freq: Freq10,
    pub night_hits: u16,
    pub night_dsc: u16,
    pub night_lora: u16,
    pub night_on: bool,
    pub dark: bool,
    pub survey_on: bool,
    pub survey_khz: u16,
    pub survey_phase: u8,
    pub survey_rssi: u8,
    pub side_lo: u8,
    pub side_hi: u8,
    pub floor: u8,
    pub heading: u16,
    pub peak: i16,
    /// Heading, in degrees, where the current Yagi sweep heard its peak.
    pub peak_deg: u16,
    pub sweep_at: u32,
    pub last_lat: i32,
    pub last_lon: i32,
    pub lora_heard: bool,
    pub dsc_heard: bool,
    /// LoRa watch preset, an index into [`LORA_PRESETS`].
    pub lora_sel: u8,
    /// Where BACK from Close Call returns: 0 the scan, 17 GPS, 24 the tools list.
    pub close_from: u8,
    /// The survey list has a station under the cursor. OK opens it only after UP or DOWN.
    pub survey_pick: bool,
}

impl State {
    /// Power-on state. A const, so `App::new` copies it from flash instead of building the station,
    /// reading and bearing arrays on the UI task's stack.
    pub const EMPTY: State = State {
        stations: [Station::EMPTY; STATION_CAP],
        station_n: 0,
        reads: [Reading { lat: 0, lon: 0, rssi: -127 }; READ_CAP],
        read_n: 0,
        bears: [Bearing { deg: 0, rssi: -127, lat: 0, lon: 0 }; BEAR_CAP],
        bear_n: 0,
        tri_freq: mhz(146) + 52_000,
        night_hits: 0,
        night_dsc: 0,
        night_lora: 0,
        night_on: false,
        dark: false,
        survey_on: false,
        survey_khz: 8810,
        survey_phase: 0,
        survey_rssi: 0,
        side_lo: 0,
        side_hi: 0,
        floor: 8,
        heading: 0,
        peak: -127,
        peak_deg: 0,
        sweep_at: 0,
        last_lat: 0,
        last_lon: 0,
        lora_heard: false,
        dsc_heard: false,
        lora_sel: 0,
        close_from: 0,
        survey_pick: false,
    };
}

impl Default for State {
    fn default() -> Self {
        State::EMPTY
    }
}

/// The radio keeps [`State`] in a static. Building it inside `App::new` put the station, reading and
/// bearing arrays on the UI task's stack. The host keeps the state in the App, so each test radio has its own.
///
/// [`State::EMPTY`] is not all zeros, so the static starts in `.bss` and is filled on the first borrow.
#[cfg(target_os = "none")]
static mut RADIO_V5: core::mem::MaybeUninit<State> = core::mem::MaybeUninit::uninit();
#[cfg(target_os = "none")]
static mut RADIO_V5_READY: bool = false;

#[cfg(target_os = "none")]
fn radio_v5() -> *mut State {
    // SAFETY: the UI task is the only owner of the v5 state.
    unsafe {
        if !RADIO_V5_READY {
            // Fill the static in place. Copying `State::EMPTY` kept the station rows in the flash image.
            let dst = (*core::ptr::addr_of_mut!(RADIO_V5)).as_mut_ptr();
            core::ptr::write_bytes(dst, 0, 1);
            let s = &mut *dst;
            for st in s.stations.iter_mut() {
                st.ps = [b' '; 8];
            }
            for r in s.reads.iter_mut() {
                r.rssi = -127;
            }
            for b in s.bears.iter_mut() {
                b.rssi = -127;
            }
            s.tri_freq = mhz(146) + 52_000;
            s.survey_khz = 8810;
            s.floor = 8;
            s.peak = -127;
            s.peak_deg = 0;
            RADIO_V5_READY = true;
        }
        (*core::ptr::addr_of_mut!(RADIO_V5)).as_mut_ptr()
    }
}

/// The v5 tool state the App holds. On the radio this is a handle to [`RADIO_V5`].
#[derive(Clone, Copy, Debug)]
pub struct Ram {
    #[cfg(not(target_os = "none"))]
    state: State,
}

impl Ram {
    pub const fn new() -> Self {
        Ram {
            #[cfg(not(target_os = "none"))]
            state: State::EMPTY,
        }
    }
}

impl core::ops::Deref for Ram {
    type Target = State;
    fn deref(&self) -> &State {
        #[cfg(target_os = "none")]
        {
            // SAFETY: the UI task is the only owner of the v5 state, and it does not alias this borrow.
            unsafe { &*radio_v5() }
        }
        #[cfg(not(target_os = "none"))]
        {
            &self.state
        }
    }
}

impl core::ops::DerefMut for Ram {
    fn deref_mut(&mut self) -> &mut State {
        #[cfg(target_os = "none")]
        {
            // SAFETY: as [`Deref::deref`], and this borrow is the only mutable one.
            unsafe { &mut *radio_v5() }
        }
        #[cfg(not(target_os = "none"))]
        {
            &mut self.state
        }
    }
}

impl State {
    /// Keep one survey station, replacing the same frequency.
    pub fn note_station(&mut self, st: Station) {
        if let Some(i) = self.stations[..self.station_n as usize].iter().position(|s| s.freq == st.freq) {
            self.stations[i] = st;
            return;
        }
        if (self.station_n as usize) < STATION_CAP {
            self.stations[self.station_n as usize] = st;
            self.station_n += 1;
        }
    }

    /// Add a drive-around reading. A full list drops the oldest.
    pub fn note_read(&mut self, r: Reading) {
        if (self.read_n as usize) == READ_CAP {
            self.reads.copy_within(1.., 0);
            self.read_n -= 1;
        }
        self.reads[self.read_n as usize] = r;
        self.read_n += 1;
    }

    /// Add a bearing. A full list drops the oldest.
    pub fn note_bear(&mut self, b: Bearing) {
        if (self.bear_n as usize) == BEAR_CAP {
            self.bears.copy_within(1.., 0);
            self.bear_n -= 1;
        }
        self.bears[self.bear_n as usize] = b;
        self.bear_n += 1;
    }

    /// Rebuild survey and track rows from a stored event. Other kinds are left to the activity log.
    pub fn replay(&mut self, ev: Event) {
        match ev.kind {
            crate::sigint::KIND_RDS => {
                let mut st = Station::EMPTY;
                st.freq = (ev.freq / 1_000) as u16;
                st.pi = ev.tone;
                st.pty = ev.extra[0];
                st.hd = ev.extra[1] != 0;
                st.rssi = ev.rssi.clamp(0, 127) as u8;
                st.ps[..4].copy_from_slice(&ev.extra[2..6]);
                st.gps = ev.gps;
                st.lat = ev.lat;
                st.lon = ev.lon;
                self.note_station(st);
            }
            crate::sigint::KIND_RDS2 => {
                if let Some(st) = self.stations[..self.station_n as usize].iter_mut().find(|s| s.freq == (ev.freq / 1_000) as u16) {
                    st.ps[4..8].copy_from_slice(&ev.extra[0..4]);
                }
            }
            crate::sigint::KIND_TRI if ev.gps => {
                self.note_read(Reading { lat: ev.lat, lon: ev.lon, rssi: ev.rssi });
                self.tri_freq = ev.freq;
            }
            crate::sigint::KIND_BEAR if ev.gps => {
                self.note_bear(Bearing { deg: ev.tone, rssi: ev.rssi, lat: ev.lat, lon: ev.lon });
            }
            _ => {}
        }
    }
}

/// HD Radio hint from SI4732 RSSI at the carrier and about 150 kHz to each side.
///
/// The SI4732 reports one channel RSSI after its FM filter. It is not a spectrum analyser.
/// An adjacent station 200 kHz away, multipath, and the chip AGC can all raise the sideband
/// reading. Treat a true result as "worth a listen", not as a decode. Not measured on a radio.
pub fn hd_likely(center: u8, lo: u8, hi: u8, floor: u8) -> bool {
    let need = floor.saturating_add(6);
    lo >= need && hi >= need && lo.saturating_add(4) <= center && hi.saturating_add(4) <= center
}

/// Weighted centroid of the readings, and a radius in metres from the spread.
/// Weight rises with RSSI. This is a rough centre, not a surveyed fix.
pub fn estimate(reads: &[Reading]) -> Option<(i32, i32, u32)> {
    if reads.is_empty() {
        return None;
    }
    let mut wsum = 0u32;
    let mut lat = 0i64;
    let mut lon = 0i64;
    for r in reads {
        let w = weight(r.rssi);
        wsum += w;
        lat += r.lat as i64 * w as i64;
        lon += r.lon as i64 * w as i64;
    }
    if wsum == 0 {
        return None;
    }
    let clat = (lat / wsum as i64) as i32;
    let clon = (lon / wsum as i64) as i32;
    let mut far = 0u32;
    for r in reads {
        far = far.max(metres(clat, clon, r.lat, r.lon));
    }
    // One reading has no spread: say so with a wide radius rather than a false point.
    let radius = if reads.len() < 3 { far.max(500) } else { far.max(50) };
    Some((clat, clon, radius))
}

/// How many of 8 compass sectors have at least one reading, seen from the estimate.
pub fn coverage(reads: &[Reading], lat: i32, lon: i32) -> u8 {
    let mut bits = 0u8;
    for r in reads {
        let dlat = r.lat - lat;
        let dlon = r.lon - lon;
        if dlat == 0 && dlon == 0 {
            continue;
        }
        let sector = sector_of(dlat, dlon);
        bits |= 1 << sector;
    }
    bits.count_ones() as u8
}

/// Intersection of two bearings, as a lat/lon. None when they are parallel or the result is behind a fix.
pub fn intersect(a: Bearing, b: Bearing) -> Option<(i32, i32)> {
    if a.deg % 180 == b.deg % 180 {
        return None;
    }
    // Local metres. 1e-7 degree latitude is about 1.11 cm; use 111320 m per degree.
    let (ax, ay) = (0i32, 0i32);
    let bx = metres_x(a.lat, b.lon - a.lon);
    let by = metres_y(b.lat - a.lat);
    let (adx, ady) = heading_vec(a.deg);
    let (bdx, bdy) = heading_vec(b.deg);
    let det = adx * bdy - ady * bdx;
    if det.abs() < 1 {
        return None;
    }
    let t = ((bx - ax) * bdy - (by - ay) * bdx) / det;
    if t < 0 {
        return None;
    }
    let x = ax + adx * t / 1000;
    let y = ay + ady * t / 1000;
    let lat = a.lat + (y as i64 * 10_000_000 / 111_320) as i32;
    let lon = a.lon + (x as i64 * 10_000_000 / lon_scale(a.lat) as i64) as i32;
    Some((lat, lon))
}

/// Standard US repeater input offset for an output frequency, in 10 Hz units. None if this is not a usual output.
pub fn repeater_offset(out: Freq10) -> Option<i32> {
    // 600 kHz on 2 m, 1.6 MHz on 1.25 m, 5 MHz on 70 cm. Signs follow the common US plan.
    // SoCal / ARRL 2 m: 146.61–146.97 and 145.11–145.49 take −600 kHz; 147.00–147.39 take +600 kHz.
    // 147.60–147.99 are inputs or simplex, not outputs.
    if in_hz(out, 145_110_000, 145_490_000) || in_hz(out, 146_610_000, 146_970_000) {
        Some(-60_000)
    } else if in_hz(out, 147_000_000, 147_390_000) {
        Some(60_000)
    } else if in_hz(out, 223_000_000, 225_000_000) {
        Some(-160_000)
    } else if in_hz(out, 440_000_000, 445_000_000) {
        Some(500_000)
    } else if in_hz(out, 447_000_000, 450_000_000) {
        Some(-500_000)
    } else {
        None
    }
}

/// US amateur bands Lookout may put on a saved channel's transmit frequency.
pub fn ham_tx(f: Freq10) -> bool {
    in_hz(f, 144_000_000, 148_000_000) || in_hz(f, 222_000_000, 225_000_000) || in_hz(f, 420_000_000, 450_000_000)
}

fn in_hz(f: Freq10, lo_hz: u32, hi_hz: u32) -> bool {
    let hz = f.saturating_mul(10);
    hz >= lo_hz && hz <= hi_hz
}

fn weight(rssi: i16) -> u32 {
    // About 1 at -120 dBm and doubling every 6 dB, capped so the sum stays small.
    let up = (rssi + 120).clamp(0, 60) as u32;
    1 + up * up
}

fn metres(lat1: i32, lon1: i32, lat2: i32, lon2: i32) -> u32 {
    let dy = metres_y(lat2 - lat1).unsigned_abs();
    let dx = metres_x(lat1, lon2 - lon1).unsigned_abs();
    // Integer hypotenuse, good enough for a radius hint.
    let (a, b) = if dx > dy { (dx, dy) } else { (dy, dx) };
    a + b / 2
}

fn metres_y(dlat: i32) -> i32 {
    (dlat as i64 * 111_320 / 10_000_000) as i32
}

fn metres_x(lat: i32, dlon: i32) -> i32 {
    (dlon as i64 * lon_scale(lat) as i64 / 10_000_000) as i32
}

fn lon_scale(lat: i32) -> i32 {
    // cos(lat) approximated; fine for a handheld radius.
    let deg = (lat / 10_000_000).unsigned_abs().min(80);
    111_320 - (deg as i32 * deg as i32) * 12
}

fn sector_of(dlat: i32, dlon: i32) -> u8 {
    let ns = dlat >= 0;
    let ew = dlon >= 0;
    let steep = dlat.unsigned_abs() > dlon.unsigned_abs();
    match (ns, ew, steep) {
        (true, true, true) => 0,
        (true, true, false) => 1,
        (false, true, false) => 2,
        (false, true, true) => 3,
        (false, false, true) => 4,
        (false, false, false) => 5,
        (true, false, false) => 6,
        (true, false, true) => 7,
    }
}

fn heading_vec(deg: u16) -> (i32, i32) {
    // Unit vector scaled by 1000. 16-point table is enough for a handheld bearing.
    const V: [(i32, i32); 16] = [
        (0, 1000),
        (383, 924),
        (707, 707),
        (924, 383),
        (1000, 0),
        (924, -383),
        (707, -707),
        (383, -924),
        (0, -1000),
        (-383, -924),
        (-707, -707),
        (-924, -383),
        (-1000, 0),
        (-924, 383),
        (-707, 707),
        (-383, 924),
    ];
    V[((deg % 360) / 23) as usize % 16]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hd_hint_needs_both_sidebands_above_the_floor() {
        assert!(hd_likely(40, 20, 22, 8));
        assert!(!hd_likely(40, 10, 22, 8));
        assert!(!hd_likely(20, 19, 19, 8));
    }

    #[test]
    fn centroid_moves_toward_the_stronger_reading() {
        let reads = [
            Reading { lat: 350_000_000, lon: -1_200_000_000, rssi: -100 },
            Reading { lat: 350_100_000, lon: -1_200_000_000, rssi: -70 },
            Reading { lat: 350_050_000, lon: -1_199_900_000, rssi: -90 },
        ];
        let (lat, _, radius) = estimate(&reads).unwrap();
        assert!(lat > 350_040_000, "{lat}");
        assert!(radius >= 50);
        assert!(coverage(&reads, lat, -1_200_000_000) >= 2);
    }

    #[test]
    fn repeater_offset_follows_the_us_plan() {
        assert_eq!(repeater_offset(mhz(146) + 94_000), Some(-60_000));
        assert_eq!(repeater_offset(mhz(147) + 12_000), Some(60_000));
        assert_eq!(repeater_offset(mhz(147) + 8_000), Some(60_000));
        assert_eq!(repeater_offset(mhz(147) + 80_000), None);
        assert_eq!(repeater_offset(mhz(146) + 52_000), None);
        assert!(ham_tx(mhz(146) + 34_000));
        assert!(!ham_tx(mhz(156) + 80_000));
    }

    #[test]
    fn lora_and_dsc_frequencies_are_in_the_receive_plan() {
        assert!(crate::freq::receivable(LORA_FREQ));
        assert!(crate::freq::receivable(DSC_FREQ));
        for &(_, f) in &LORA_PRESETS {
            assert!(crate::freq::receivable(f), "{f}");
        }
        assert_eq!(lora_preset(0).1, LORA_FREQ);
        assert_eq!(lora_preset(10).0, "MeshCore");
    }
}
