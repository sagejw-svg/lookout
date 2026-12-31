//! Receive-only activity scan: scan profiles, a hit record, and the log of frequencies already heard.
//! The scanner never keys the transmitter. Wi-Fi, Bluetooth and P25 are outside what this hardware can decode;
//! a carrier on a scanned frequency is logged as activity only.

use crate::bandplan;
use crate::freq::{mhz, Freq10};
use crate::layout;

/// Frequencies kept in RAM and in the SPI log. The on-radio lists need every row in RAM, so this is the
/// radio's limit; the free SPI region could hold more records than RAM can index.
/// v7 keeps 80 rows: Close Call's list, the event ring and unattended mode took the RAM the older
/// 192-row log used, and the nested stack check has to pass with those features in.
pub const LOG_CAP: usize = 80;
/// Largest log an older build may have stored. A load keeps the first [`LOG_CAP`] rows.
pub const LOG_CAP_SAVED: usize = 192;
/// One saved record. v4 adds a GPS position and a Close Call flag.
pub const REC: usize = 56;
/// v2 and v3 records, still read.
pub const REC_V2: usize = 44;
/// Header size of the v2–v4 packed log, still read when an older dump is decoded.
pub const HDR: usize = 64;
/// v1 log, still read from [`layout::CONFIG_FREE`].
pub const MAGIC_V1: [u8; 4] = *b"LK01";
/// v2 and v3 header, still read. Records were 44 bytes.
pub const MAGIC_V2: [u8; 4] = *b"LK02";
/// v4 header, still read from the old log sectors.
pub const MAGIC: [u8; 4] = *b"LK04";
/// Old v2–v4 record sectors, still read once so a dump from before this layout can be replayed.
pub const LOG_SPI_OLD: u32 = layout::FREE.start;
pub const LOG_SECTORS: u32 = 3;
pub const PREFS_SPI_OLD: u32 = LOG_SPI_OLD + LOG_SECTORS * 4096;

/// Lookout's regions sit at the top of [`layout::FREE`], so Ferrite can grow into the bottom.
/// Prefs copy A, the last sector of FREE.
pub const PREFS_A: u32 = layout::FREE.end - 4096;
/// Prefs copy B, the sector below A.
pub const PREFS_B: u32 = PREFS_A - 4096;
/// Append-only event ring: 8 sectors under the prefs copies.
pub const RING_SECTORS: u32 = 8;
pub const RING_SPI: u32 = PREFS_B - RING_SECTORS * 4096;
/// One event record.
pub const EV: usize = 32;
/// Events kept in RAM after the flash queue takes them. Bring-up never writes the ring, so this is the
/// list the cable can still read, and bring-up keeps 21. A TX image writes the flash ring, and v10
/// keeps 13 there: the trail, the longer live-view readout, and the charging flag took the RAM, and
/// these 8 fewer events return that RAM and the nested stack margin.
#[cfg(feature = "bench")]
pub const RAM_EV: usize = 21;
#[cfg(not(feature = "bench"))]
pub const RAM_EV: usize = 13;
/// Events that fit in one ring sector.
pub const EV_PER_SECTOR: u32 = 4096 / EV as u32;
/// Bottom of the Lookout writes. The Close Call copies sit above the old log and prefs.
pub const FREE_KEEP: u32 = crate::closecall::COPY_B;

/// Fast-pass step, ms. The Radio task's range scan uses this (SCAN-21).
pub const STEP_MS: u32 = crate::scan::FAST_STEP_MS;
/// Birdie-search dwell on each 25 kHz point, ms. Two sweeps stay under five minutes.
pub const BIRDIE_STEP_MS: u32 = 40;
/// How long a hit stays so DTMF can arrive, ms.
pub const DWELL_MS: u32 = 1_200;
/// How long tone search may run on a hit before the scan moves on, ms.
pub const TONE_MS: u32 = 3_000;
/// Listen-on-hit hang after the carrier drops, ms.
pub const LISTEN_HANG_DEFAULT: u16 = 3_000;
/// US APRS channel. A scan hit here is data, so Listen on hit stays quiet.
pub const APRS_FREQ: Freq10 = mhz(144) + 39_000;
/// Fast-pass margin above the learned noise floor, dB. Same figure as the Radio task.
pub const MARGIN_DB: i16 = 10;
/// Event kinds written to the ring.
pub const KIND_HIT: u8 = 1;
pub const KIND_CLOSE: u8 = 2;
pub const KIND_SAME: u8 = 3;
pub const KIND_APRS: u8 = 4;
pub const KIND_CW: u8 = 5;
pub const KIND_COUNTER: u8 = 6;
/// v5: RDS station, first half of PS in `extra`.
pub const KIND_RDS: u8 = 7;
/// v5: second half of the RDS station name.
pub const KIND_RDS2: u8 = 8;
/// v5: drive-around RSSI sample.
pub const KIND_TRI: u8 = 9;
/// v5: Yagi bearing. Heading in `tone`.
pub const KIND_BEAR: u8 = 10;
/// v5: DSC channel activity. Not a decoded call.
pub const KIND_DSC: u8 = 11;
/// v5: 900 MHz burst. Activity only.
pub const KIND_LORA: u8 = 12;
/// Seconds one open stayed on a frequency. `extra[1..5]` is the duration. Does not add a hit.
pub const KIND_DWELL: u8 = 13;
/// Zero every row's hit count and open time. Later hits count again.
pub const KIND_RESET: u8 = 14;
/// Last event kind the ring accepts.
pub const KIND_LAST: u8 = KIND_RESET;
/// Quiet steps between priority looks.
pub const PRIORITY_EVERY: u8 = 8;
/// Packed log: header plus records.
pub const PACK_MAX: usize = HDR + LOG_CAP * REC;
/// RSSI samples kept for the sparkline.
pub const SPARK: usize = 8;

/// Scan profiles the scan screen can pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Profile {
    Everything = 0,
    Harbor = 1,
    Ham = 2,
    Air = 3,
    Railroad = 4,
}

impl Profile {
    pub const ALL: [Profile; 5] = [
        Profile::Everything,
        Profile::Harbor,
        Profile::Ham,
        Profile::Air,
        Profile::Railroad,
    ];

    pub fn from_id(id: u8) -> Profile {
        match id {
            1 => Profile::Harbor,
            2 => Profile::Ham,
            3 => Profile::Air,
            4 => Profile::Railroad,
            _ => Profile::Everything,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Profile::Everything => "Everything",
            Profile::Harbor => "Harbor",
            Profile::Ham => "Ham",
            Profile::Air => "Air",
            Profile::Railroad => "Railroad",
        }
    }

    /// Bands this profile's activity bars show.
    pub fn bands(self) -> &'static [Band] {
        self.bands_wx(true)
    }

    /// Activity bars. NOAA is left out when Scan WX is off.
    pub fn bands_wx(self, scan_wx: bool) -> &'static [Band] {
        match (self, scan_wx) {
            (Profile::Harbor, true) => &[Band::Marine, Band::Noaa, Band::Ham2m, Band::Ham70],
            (Profile::Harbor, false) => &[Band::Marine, Band::Ham2m, Band::Ham70],
            (Profile::Ham, _) => &[Band::Ham2m, Band::Ham125, Band::Ham70, Band::Ham6],
            (Profile::Air, _) => &[Band::Air],
            (Profile::Railroad, _) => &[Band::Public],
            (Profile::Everything, true) => &[
                Band::Noaa,
                Band::Marine,
                Band::Gmrs,
                Band::Murs,
                Band::Ham2m,
                Band::Ham125,
                Band::Ham70,
                Band::Air,
                Band::Ham6,
                Band::Public,
                Band::Wide,
                Band::Ism,
            ],
            (Profile::Everything, false) => &[
                Band::Marine,
                Band::Gmrs,
                Band::Murs,
                Band::Ham2m,
                Band::Ham125,
                Band::Ham70,
                Band::Air,
                Band::Ham6,
                Band::Public,
                Band::Wide,
                Band::Ism,
            ],
        }
    }
}

/// A band the activity bars count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Noaa,
    Marine,
    Gmrs,
    Murs,
    Ham2m,
    Ham125,
    Ham70,
    Air,
    Ham6,
    Public,
    Wide,
    /// 902-928 MHz, the 33 cm amateur band and the US ISM segment LoRa uses.
    Ism,
}

impl Band {
    pub fn name(self) -> &'static str {
        match self {
            Band::Noaa => "NOAA",
            Band::Marine => "Marine",
            Band::Gmrs => "GMRS",
            Band::Murs => "MURS",
            Band::Ham2m => "2 m",
            Band::Ham125 => "1.25 m",
            Band::Ham70 => "70 cm",
            Band::Air => "Air",
            Band::Ham6 => "6 m",
            Band::Public => "Public",
            Band::Wide => "700/800",
            Band::Ism => "33 cm",
        }
    }
}

/// Which bar a frequency belongs to.
pub fn band_of(f: Freq10) -> Band {
    let label = bandplan::label(f);
    if label.starts_with("NOAA") {
        Band::Noaa
    } else if label.starts_with("Marine") {
        Band::Marine
    } else if label == "FRS/GMRS" {
        Band::Gmrs
    } else if label == "MURS" {
        Band::Murs
    } else if label.starts_with("2m") || label == "Ham 2m" || (mhz(144)..mhz(148)).contains(&f) {
        Band::Ham2m
    } else if (mhz(222)..mhz(225)).contains(&f) {
        Band::Ham125
    } else if label.starts_with("70cm") || (mhz(420)..mhz(450)).contains(&f) {
        Band::Ham70
    } else if label.starts_with("Air") || bandplan::am(f) {
        Band::Air
    } else if (mhz(50)..mhz(54)).contains(&f) {
        Band::Ham6
    } else if label == "Public safety" {
        Band::Public
    } else if label.starts_with("700/800") {
        Band::Wide
    } else if (mhz(902)..mhz(928)).contains(&f) {
        Band::Ism
    } else {
        Band::Public
    }
}

/// One range a Ferrite VFO scan walks for a Busy-bands entry. `hi` is included.
/// Public safety and 700/800 MHz are more than one range; each keeps the band's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanSpan {
    pub band: Band,
    pub lo: Freq10,
    pub hi: Freq10,
    pub step: Freq10,
    pub am: bool,
}

/// Busy-band ranges, NOAA first. Scan WX off skips that first row.
/// Ends are stored alone; band, step, and AM follow the row.
const SPAN_LH: &[(Freq10, Freq10)] = &[
    (mhz(162) + 40_000, mhz(162) + 55_000),
    (mhz(156), mhz(162) + 2_500),
    (mhz(462) + 55_000, mhz(467) + 72_500),
    (mhz(151) + 82_000, mhz(154) + 60_000),
    (mhz(144), mhz(148) - 500),
    (mhz(222), mhz(225) - 500),
    (mhz(420), mhz(450) - 1_250),
    (mhz(108), mhz(137) - 2_500),
    (mhz(50), mhz(54) - 500),
    (mhz(150) + 80_000, mhz(156) - 1_250),
    (mhz(158) + 70_000, mhz(162) - 1_250),
    (mhz(453), mhz(454) - 1_250),
    (mhz(458), mhz(460) - 1_250),
    (mhz(460), mhz(462) - 1_250),
    (mhz(465), mhz(470) - 1_250),
    (mhz(769), mhz(775) - 2_500),
    (mhz(799), mhz(806) - 2_500),
    (mhz(806), mhz(824) - 2_500),
    (mhz(851), mhz(869) - 2_500),
    (mhz(902), mhz(928) - 2_500),
];

fn span_row(i: usize) -> ScanSpan {
    let (lo, hi) = SPAN_LH[i];
    let (band, step, am) = match i {
        0 => (Band::Noaa, 2_500, false),
        1 => (Band::Marine, 2_500, false),
        2 => (Band::Gmrs, 1_250, false),
        3 => (Band::Murs, 500, false),
        4 => (Band::Ham2m, 500, false),
        5 => (Band::Ham125, 500, false),
        6 => (Band::Ham70, 1_250, false),
        7 => (Band::Air, 2_500, true),
        8 => (Band::Ham6, 500, false),
        9..=14 => (Band::Public, 1_250, false),
        15..=18 => (Band::Wide, 2_500, false),
        _ => (Band::Ism, 2_500, false),
    };
    ScanSpan { band, lo, hi, step, am }
}

/// How many Busy-band scan ranges. NOAA is included only when Scan WX is on.
pub fn scan_span_count(scan_wx: bool) -> usize {
    SPAN_LH.len() - usize::from(!scan_wx)
}

/// Scan range `i` of the Busy bands list. NOAA is included only when Scan WX is on.
pub fn scan_span(scan_wx: bool, i: usize) -> Option<ScanSpan> {
    let row = i + usize::from(!scan_wx);
    (row < SPAN_LH.len()).then(|| span_row(row))
}

/// The span a frequency sits in, or none. Unlisted frequencies are not guessed as Public.
pub fn span_at(f: Freq10, scan_wx: bool) -> Option<usize> {
    (0..scan_span_count(scan_wx)).find(|&i| {
        let s = scan_span(scan_wx, i).unwrap();
        (s.lo..=s.hi).contains(&f)
    })
}

/// One place the scanner listens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub freq: Freq10,
    pub am: bool,
}

/// One logged frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub freq: Freq10,
    pub count: u16,
    /// Seconds since boot of the first and latest hit.
    pub first_s: u32,
    pub last_s: u32,
    /// Clock minute of day, or `0xFFFF` when the radio has no clock.
    pub first_clock: u16,
    pub last_clock: u16,
    /// Strongest RSSI, dBm.
    pub rssi: i16,
    pub last_rssi: i16,
    pub tone: u16,
    pub dtmf: [u8; 8],
    pub dtmf_n: u8,
    /// Recent RSSI samples, oldest first. `-128` means empty.
    pub spark: [i8; SPARK],
    /// First heard since the log was cleared or the radio started, until the row is opened.
    pub fresh: bool,
    /// Latitude and longitude × 1e7 when [`Hit::gps`] is set.
    pub lat: i32,
    pub lon: i32,
    /// A GPS fix was logged with this hit.
    pub gps: bool,
    /// Heard by Close Call.
    pub close: bool,
    /// Seconds this frequency has been open, summed across sessions.
    pub open_s: u32,
}

impl Hit {
    pub const EMPTY: Hit = Hit {
        freq: 0,
        count: 0,
        first_s: 0,
        last_s: 0,
        first_clock: 0xFFFF,
        last_clock: 0xFFFF,
        rssi: 0,
        last_rssi: 0,
        tone: 0,
        dtmf: [0; 8],
        dtmf_n: 0,
        spark: [-128; SPARK],
        fresh: false,
        lat: 0,
        lon: 0,
        gps: false,
        close: false,
        open_s: 0,
    };

    pub fn label(&self) -> &'static str {
        bandplan::label(self.freq)
    }

    /// A new hit from the scanner. `count` starts at 1.
    pub fn heard(
        freq: Freq10,
        at_s: u32,
        clock: u16,
        rssi: i16,
        tone: u16,
        dtmf: [u8; 8],
        dtmf_n: u8,
    ) -> Hit {
        let mut h = Hit {
            freq,
            count: 1,
            first_s: at_s,
            last_s: at_s,
            first_clock: clock,
            last_clock: clock,
            rssi,
            last_rssi: rssi,
            tone,
            dtmf,
            dtmf_n,
            spark: [-128; SPARK],
            fresh: true,
            lat: 0,
            lon: 0,
            gps: false,
            close: false,
            open_s: 0,
        };
        h.push_spark(rssi);
        h
    }

    fn push_spark(&mut self, rssi: i16) {
        self.spark.copy_within(1..SPARK, 0);
        self.spark[SPARK - 1] = rssi.clamp(-127, 0) as i8;
    }
}

/// The radio keeps the hit rows in a static. Returning `[Hit; LOG_CAP]` from `Log::default` put that
/// array on the UI task's stack, over the stack's room. The host keeps the rows in the `Log` itself.
///
/// `Hit::EMPTY` is not all zeros (`first_clock` is `0xFFFF`, spark samples are `-128`), so a plain
/// static would sit in `.data` and cost [`LOG_CAP`] × 56 bytes of the flash image. The rows start
/// uninitialised in `.bss` and are filled with [`Hit::EMPTY`] on the first access.
#[cfg(target_os = "none")]
static mut RADIO_HITS: [core::mem::MaybeUninit<Hit>; LOG_CAP] = [const { core::mem::MaybeUninit::uninit() }; LOG_CAP];
#[cfg(target_os = "none")]
static mut RADIO_HITS_READY: bool = false;

#[cfg(target_os = "none")]
fn radio_hits_ready() {
    // SAFETY: the UI task is the only owner of the activity log.
    unsafe {
        if RADIO_HITS_READY {
            return;
        }
        let rows = &mut *core::ptr::addr_of_mut!(RADIO_HITS);
        for slot in rows.iter_mut() {
            slot.write(Hit::EMPTY);
        }
        RADIO_HITS_READY = true;
    }
}
/// Location id for each radio hit row. Kept apart so [`Hit`] stays 56 bytes.
#[cfg(target_os = "none")]
static mut RADIO_PLACE: [u8; LOG_CAP] = [0; LOG_CAP];
#[cfg(target_os = "none")]
const _: () = assert!(core::mem::size_of::<Hit>() == 56);
/// Recent events, oldest first once the ring has wrapped. On the radio this lives in a static.
#[cfg(target_os = "none")]
static mut RADIO_EV: [Event; RAM_EV] = [Event::EMPTY; RAM_EV];

/// Frequencies heard, newest last-seen first in [`Log::get`].
#[derive(Clone, Debug)]
pub struct Log {
    #[cfg(not(target_os = "none"))]
    hits: [Hit; LOG_CAP],
    /// Active location for each row. On the radio this lives in [`RADIO_PLACE`].
    #[cfg(not(target_os = "none"))]
    places: [u8; LOG_CAP],
    n: u16,
    /// Hits counted in each clock hour, or in each hour since boot when the clock is unset.
    pub hours: [u16; 24],
    /// Profile last chosen on the scan screen.
    pub profile: u8,
    /// Set when the log changed and still needs a flash write.
    pub dirty: bool,
    /// Events waiting to be appended. A full queue drops the oldest waiting event; the RAM row stays.
    pub pending: [Event; 4],
    pub pending_n: u8,
    /// Next sequence number for the ring.
    pub seq: u16,
    /// A flash write was refused. The scan keeps the RAM log.
    pub flash_refused: bool,
    /// Events kept after [`Log::take_pending`]. Not cleared when the flash ring is written.
    #[cfg(not(target_os = "none"))]
    ram: [Event; RAM_EV],
    ram_n: u8,
    ram_at: u8,
}

// Host rows are not zero: an empty hit has no clock (`0xFFFF`) and an empty sparkline (`-128`).
#[cfg_attr(target_os = "none", allow(clippy::derivable_impls))]
impl Default for Log {
    fn default() -> Self {
        Log {
            #[cfg(not(target_os = "none"))]
            hits: [Hit::EMPTY; LOG_CAP],
            #[cfg(not(target_os = "none"))]
            places: [0; LOG_CAP],
            n: 0,
            hours: [0; 24],
            profile: 0,
            dirty: false,
            pending: [Event {
                kind: 0,
                gps: false,
                freq: 0,
                rssi: 0,
                tone: 0,
                at_s: 0,
                lat: 0,
                lon: 0,
                seq: 0,
                extra: [0; 6],
            }; 4],
            pending_n: 0,
            seq: 1,
            flash_refused: false,
            #[cfg(not(target_os = "none"))]
            ram: [Event::EMPTY; RAM_EV],
            ram_n: 0,
            ram_at: 0,
        }
    }
}

impl Log {
    fn rows(&self) -> &[Hit] {
        #[cfg(target_os = "none")]
        {
            radio_hits_ready();
            // SAFETY: the UI task is the only owner of the activity log, and it does not alias this slice.
            // Every slot was written by `radio_hits_ready`.
            unsafe { core::slice::from_raw_parts(core::ptr::addr_of!(RADIO_HITS).cast::<Hit>(), LOG_CAP) }
        }
        #[cfg(not(target_os = "none"))]
        {
            &self.hits
        }
    }

    fn rows_mut(&mut self) -> &mut [Hit] {
        #[cfg(target_os = "none")]
        {
            radio_hits_ready();
            // SAFETY: as [`Log::rows`], and this borrow is the only mutable one.
            unsafe { core::slice::from_raw_parts_mut(core::ptr::addr_of_mut!(RADIO_HITS).cast::<Hit>(), LOG_CAP) }
        }
        #[cfg(not(target_os = "none"))]
        {
            &mut self.hits
        }
    }

    pub fn len(&self) -> usize {
        self.n as usize
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// Newest last-seen first.
    pub fn get(&self, i: usize) -> Option<Hit> {
        (i < self.len()).then(|| self.rows()[i])
    }

    /// The row for `freq`, within 5 kHz.
    pub fn find(&self, freq: Freq10) -> Option<Hit> {
        let n = self.len();
        self.rows()[..n].iter().copied().find(|h| h.freq.abs_diff(freq) <= 500)
    }

    /// Mix of every row's count and open time, so a screen redraws when either changes.
    pub fn tally(&self) -> u32 {
        let mut n = 0u32;
        for h in self.rows()[..self.len()].iter() {
            n = n.wrapping_add(h.count as u32).wrapping_add(h.open_s).wrapping_add(h.freq);
        }
        n
    }

    /// Add seconds this frequency stayed open, and remember the duration in the ring.
    pub fn add_open(&mut self, freq: Freq10, secs: u32) {
        if !self.add_open_ram(freq, secs) {
            return;
        }
        let mut extra = [0u8; 6];
        extra[1..5].copy_from_slice(&secs.to_le_bytes());
        self.queue_mark(KIND_DWELL, freq, extra);
    }

    fn add_open_ram(&mut self, freq: Freq10, secs: u32) -> bool {
        let n = self.len();
        let Some(i) = self.rows()[..n].iter().position(|h| h.freq.abs_diff(freq) <= 500) else {
            return false;
        };
        let rows = self.rows_mut();
        rows[i].open_s = rows[i].open_s.saturating_add(secs);
        self.dirty = true;
        true
    }

    /// Zero every row's hit count and open time. The frequencies stay.
    pub fn reset_counts(&mut self) {
        self.reset_counts_ram();
        self.queue_mark(KIND_RESET, 0, [0; 6]);
    }

    fn reset_counts_ram(&mut self) {
        let n = self.len();
        for h in self.rows_mut()[..n].iter_mut() {
            h.count = 0;
            h.open_s = 0;
        }
        self.dirty = true;
    }

    fn queue_mark(&mut self, kind: u8, freq: Freq10, extra: [u8; 6]) {
        if self.pending_n as usize == self.pending.len() {
            self.pending.copy_within(1.., 0);
            self.pending_n -= 1;
        }
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1).max(1);
        let ev = Event {
            kind,
            gps: false,
            freq,
            rssi: 0,
            tone: 0,
            at_s: 0,
            lat: 0,
            lon: 0,
            seq,
            extra,
        };
        self.pending[self.pending_n as usize] = ev;
        self.pending_n += 1;
        self.remember(ev);
    }

    /// Location id stored with row `i`.
    pub fn place(&self, i: usize) -> u8 {
        if i >= self.len() {
            return 0;
        }
        #[cfg(target_os = "none")]
        {
            // SAFETY: as [`Log::rows`].
            unsafe { (*core::ptr::addr_of!(RADIO_PLACE))[i] }
        }
        #[cfg(not(target_os = "none"))]
        {
            self.places[i]
        }
    }

    fn set_place(&mut self, i: usize, place: u8) {
        if i >= LOG_CAP {
            return;
        }
        #[cfg(target_os = "none")]
        {
            // SAFETY: as [`Log::rows_mut`].
            unsafe { (*core::ptr::addr_of_mut!(RADIO_PLACE))[i] = place };
        }
        #[cfg(not(target_os = "none"))]
        {
            self.places[i] = place;
        }
    }

    fn places_copy_within(&mut self, src: core::ops::Range<usize>, dest: usize) {
        #[cfg(target_os = "none")]
        {
            // SAFETY: as [`Log::rows_mut`].
            unsafe { (*core::ptr::addr_of_mut!(RADIO_PLACE)).copy_within(src, dest) };
        }
        #[cfg(not(target_os = "none"))]
        {
            self.places.copy_within(src, dest);
        }
    }

    /// `last_s` is `now_ms / 1000`. The millisecond clock wraps at 2^32, so these seconds wrap at 2^32/1000.
    fn newer_s(a: u32, b: u32) -> bool {
        const WRAP: u32 = u32::MAX / 1000 + 1;
        if a == b {
            return false;
        }
        let fwd = if a >= b { a - b } else { a + WRAP - b };
        fwd < WRAP / 2
    }

    /// The `i`th frequency by hit count, highest first. Ties keep the newer last-seen first.
    pub fn busiest(&self, i: usize) -> Option<Hit> {
        if i >= self.len() {
            return None;
        }
        let mut order = [0u16; LOG_CAP];
        for (k, slot) in order.iter_mut().enumerate().take(self.len()) {
            *slot = k as u16;
        }
        let n = self.len();
        let rows = self.rows();
        order[..n].sort_unstable_by(|&a, &b| {
            let (ha, hb) = (rows[a as usize], rows[b as usize]);
            // last_s is seconds of the millisecond clock, which wraps. A later time is the
            // smaller wrapping distance forward, so a tie still puts the newer hit first.
            hb.count.cmp(&ha.count).then_with(|| {
                if ha.last_s == hb.last_s {
                    core::cmp::Ordering::Equal
                } else if Self::newer_s(ha.last_s, hb.last_s) {
                    core::cmp::Ordering::Less
                } else {
                    core::cmp::Ordering::Greater
                }
            })
        });
        Some(rows[order[i] as usize])
    }

    /// Strongest logged peak on the bands this profile draws.
    /// Lockouts, accepted birdies, and birdie-search candidates are skipped.
    /// A peak at or below `floor` is not a signal.
    pub fn strongest_peak(&self, prefs: &Prefs, bands: &[Band], floor: i16) -> Option<(Freq10, i16)> {
        let mut best: Option<(Freq10, i16)> = None;
        for i in 0..self.len() {
            let Some(hit) = self.get(i) else { continue };
            if hit.rssi <= floor || prefs.ignored(hit.freq) || birdie_candidate(prefs, hit.freq) {
                continue;
            }
            if !bands.contains(&band_of(hit.freq)) {
                continue;
            }
            if best.is_none_or(|(_, rssi)| hit.rssi > rssi) {
                best = Some((hit.freq, hit.rssi));
            }
        }
        best
    }

    /// Hits logged for one band.
    pub fn band_hits(&self, band: Band) -> u16 {
        self.rows()[..self.len()]
            .iter()
            .filter(|h| band_of(h.freq) == band)
            .map(|h| h.count)
            .fold(0u16, u16::saturating_add)
    }

    /// True when no logged hit is within 5 kHz of `f`.
    pub fn is_new(&self, f: Freq10) -> bool {
        !self.rows()[..self.len()]
            .iter()
            .any(|h| h.freq.abs_diff(f) <= 500)
    }

    /// Record a hit. A frequency already in the log updates that row and is not new.
    /// Returns true when this frequency was not in the log.
    pub fn note(&mut self, hit: Hit) -> bool {
        self.note_at(hit, 0)
    }

    /// Record a hit and the location that was active.
    pub fn note_at(&mut self, hit: Hit, place: u8) -> bool {
        let hour = if hit.last_clock != 0xFFFF {
            (hit.last_clock / 60) as usize % 24
        } else {
            (hit.last_s / 3600) as usize % 24
        };
        self.hours[hour] = self.hours[hour].saturating_add(1);
        let n = self.len();
        if let Some(i) = self.rows()[..n].iter().position(|h| h.freq.abs_diff(hit.freq) <= 500) {
            let mut old = self.rows()[i];
            old.count = old.count.saturating_add(1);
            old.last_s = hit.last_s;
            old.last_clock = hit.last_clock;
            old.last_rssi = hit.last_rssi;
            if hit.rssi > old.rssi {
                old.rssi = hit.rssi;
            }
            old.push_spark(hit.last_rssi);
            if hit.tone != 0 {
                old.tone = hit.tone;
            }
            if hit.dtmf_n != 0 {
                old.dtmf = hit.dtmf;
                old.dtmf_n = hit.dtmf_n;
            }
            if hit.gps {
                old.lat = hit.lat;
                old.lon = hit.lon;
                old.gps = true;
            }
            if hit.close {
                old.close = true;
            }
            let kept = if place != 0 { place } else { self.place(i) };
            let rows = self.rows_mut();
            rows.copy_within(0..i, 1);
            rows[0] = old;
            self.places_copy_within(0..i, 1);
            self.set_place(0, kept);
            self.dirty = true;
            self.queue_at(old, kept, if old.close { KIND_CLOSE } else { KIND_HIT });
            return false;
        }
        if n == LOG_CAP {
            // Drop the quietest, oldest row so a full log still keeps regular traffic.
            let mut drop = 0usize;
            let rows = self.rows();
            for i in 1..LOG_CAP {
                let a = rows[i];
                let b = rows[drop];
                let older = a.count < b.count || (a.count == b.count && Self::newer_s(b.last_s, a.last_s));
                if older {
                    drop = i;
                }
            }
            let last = rows[LOG_CAP - 1];
            let last_place = self.place(LOG_CAP - 1);
            self.rows_mut()[drop] = last;
            self.set_place(drop, last_place);
            self.n -= 1;
        }
        let n = self.len();
        let rows = self.rows_mut();
        rows.copy_within(0..n, 1);
        rows[0] = hit;
        self.places_copy_within(0..n, 1);
        self.set_place(0, place);
        self.n = (n + 1) as u16;
        self.dirty = true;
        self.queue_at(hit, place, if hit.close { KIND_CLOSE } else { KIND_HIT });
        true
    }

    /// Queue one event for the append-only ring.
    pub fn queue(&mut self, hit: Hit, kind: u8) {
        self.queue_at(hit, 0, kind);
    }

    fn queue_at(&mut self, hit: Hit, place: u8, kind: u8) {
        if self.pending_n as usize == self.pending.len() {
            self.pending.copy_within(1.., 0);
            self.pending_n -= 1;
        }
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1).max(1);
        let ev = Event {
            kind,
            gps: hit.gps,
            freq: hit.freq,
            rssi: hit.rssi,
            tone: hit.tone,
            at_s: hit.last_s,
            lat: hit.lat,
            lon: hit.lon,
            seq,
            extra: [place, 0, 0, 0, 0, 0],
        };
        self.pending[self.pending_n as usize] = ev;
        self.pending_n += 1;
        self.remember(ev);
    }

    /// Queue a v5 event. `extra` holds the RDS bytes the 32-byte record has room for.
    pub fn queue_v5(&mut self, kind: u8, freq: Freq10, rssi: i16, tone: u16, at_s: u32, gps: bool, lat: i32, lon: i32, extra: [u8; 6]) {
        if self.pending_n as usize == self.pending.len() {
            self.pending.copy_within(1.., 0);
            self.pending_n -= 1;
        }
        let seq = self.seq;
        self.seq = self.seq.wrapping_add(1).max(1);
        let ev = Event {
            kind,
            gps,
            freq,
            rssi,
            tone,
            at_s,
            lat,
            lon,
            seq,
            extra,
        };
        self.pending[self.pending_n as usize] = ev;
        self.pending_n += 1;
        self.remember(ev);
        self.dirty = true;
    }

    /// Keep the event in the RAM ring. [`Log::take_pending`] does not remove it.
    fn remember(&mut self, ev: Event) {
        let i = self.ram_at as usize % RAM_EV;
        #[cfg(target_os = "none")]
        unsafe {
            (*core::ptr::addr_of_mut!(RADIO_EV))[i] = ev;
        }
        #[cfg(not(target_os = "none"))]
        {
            self.ram[i] = ev;
        }
        self.ram_at = self.ram_at.wrapping_add(1);
        self.ram_n = self.ram_n.saturating_add(1).min(RAM_EV as u8);
    }

    /// Events still in RAM, oldest first.
    pub fn ram_len(&self) -> u8 {
        self.ram_n
    }

    /// RAM event `i`, oldest first.
    pub fn ram_get(&self, i: u8) -> Option<Event> {
        if i >= self.ram_n {
            return None;
        }
        let start = if self.ram_n as usize == RAM_EV { self.ram_at } else { 0 };
        let at = (start as usize + i as usize) % RAM_EV;
        #[cfg(target_os = "none")]
        unsafe {
            Some((*core::ptr::addr_of!(RADIO_EV))[at])
        }
        #[cfg(not(target_os = "none"))]
        {
            Some(self.ram[at])
        }
    }

    /// Take the waiting events and clear the queue.
    pub fn take_pending(&mut self) -> ([Event; 4], u8) {
        let n = self.pending_n;
        let out = self.pending;
        self.pending_n = 0;
        (out, n)
    }

    /// Replay a stored event into the RAM log without queueing it again.
    pub fn replay(&mut self, ev: Event) {
        if ev.kind == KIND_RESET {
            let pending = self.pending_n;
            self.reset_counts_ram();
            self.pending_n = pending;
            self.dirty = false;
            return;
        }
        if ev.kind == KIND_DWELL {
            let secs = u32::from_le_bytes(ev.extra[1..5].try_into().unwrap_or([0; 4]));
            let pending = self.pending_n;
            self.add_open_ram(ev.freq, secs);
            self.pending_n = pending;
            self.dirty = false;
            return;
        }
        if ev.kind > KIND_COUNTER {
            return;
        }
        let mut hit = Hit::heard(ev.freq, ev.at_s, 0xFFFF, ev.rssi, ev.tone, [0; 8], 0);
        hit.gps = ev.gps;
        hit.lat = ev.lat;
        hit.lon = ev.lon;
        hit.close = ev.kind == KIND_CLOSE || ev.kind == KIND_COUNTER;
        let pending = self.pending_n;
        self.note(hit);
        self.pending_n = pending;
        self.dirty = false;
    }

    /// The user opened this row: it is no longer marked new.
    pub fn seen(&mut self, freq: Freq10) {
        let n = self.len();
        if let Some(h) = self.rows_mut()[..n].iter_mut().find(|h| h.freq == freq) {
            h.fresh = false;
        }
    }

    pub fn clear(&mut self) {
        let profile = self.profile;
        self.n = 0;
        self.hours = [0; 24];
        self.profile = profile;
        self.dirty = true;
        for h in self.rows_mut() {
            *h = Hit::EMPTY;
        }
    }

    /// Bytes [`Log::pack`] writes for the current rows.
    pub fn packed_len(&self) -> usize {
        HDR + self.len() * REC
    }

    /// Copy packed bytes starting at `off` into `out`. Used to write the log a flash page at a time.
    pub fn pack_at(&self, off: usize, out: &mut [u8]) {
        let n = self.len();
        let total = HDR + n * REC;
        for (i, slot) in out.iter_mut().enumerate() {
            let at = off + i;
            *slot = if at >= total {
                0
            } else if at < 4 {
                MAGIC[at]
            } else if at < 6 {
                (n as u16).to_le_bytes()[at - 4]
            } else if at == 6 {
                self.profile
            } else if at < 8 {
                0
            } else if (8..8 + 48).contains(&at) {
                let h = (at - 8) / 2;
                self.hours[h].to_le_bytes()[(at - 8) % 2]
            } else if at < HDR {
                0
            } else {
                let rec = (at - HDR) / REC;
                let byte = (at - HDR) % REC;
                let mut raw = [0u8; REC];
                if let Some(h) = self.get(rec) {
                    pack_hit(&h, self.place(rec), &mut raw);
                }
                raw[byte]
            };
        }
    }

    /// Pack header and records. Returns the byte count.
    pub fn pack(&self, out: &mut [u8]) -> usize {
        let n = self.len();
        let need = HDR + n * REC;
        if out.len() < need {
            return 0;
        }
        out[..need].fill(0);
        out[..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&(n as u16).to_le_bytes());
        out[6] = self.profile;
        for (i, h) in self.hours.iter().enumerate() {
            out[8 + i * 2..10 + i * 2].copy_from_slice(&h.to_le_bytes());
        }
        for (i, h) in self.rows()[..n].iter().enumerate() {
            pack_hit(h, self.place(i), &mut out[HDR + i * REC..HDR + (i + 1) * REC]);
        }
        need
    }

    /// Load a v2 packed log, or a v1 log still sitting in the old sector.
    pub fn unpack(&mut self, buf: &[u8]) {
        self.n = 0;
        self.hours = [0; 24];
        self.profile = 0;
        self.dirty = false;
        for h in self.rows_mut() {
            *h = Hit::EMPTY;
        }
        if buf.len() >= 8 && buf[..4] == MAGIC_V1 {
            self.unpack_v1(buf);
            return;
        }
        let rec = if buf.len() >= 4 && buf[..4] == MAGIC {
            REC
        } else if buf.len() >= 4 && buf[..4] == MAGIC_V2 {
            REC_V2
        } else {
            return;
        };
        if buf.len() < HDR {
            return;
        }
        let n = u16::from_le_bytes([buf[4], buf[5]]) as usize;
        if n > LOG_CAP_SAVED || buf.len() < HDR + n * rec {
            return;
        }
        self.profile = buf[6];
        for i in 0..24 {
            self.hours[i] = u16::from_le_bytes([buf[8 + i * 2], buf[9 + i * 2]]);
        }
        let keep = n.min(LOG_CAP);
        for i in 0..keep {
            let recb = &buf[HDR + i * rec..HDR + (i + 1) * rec];
            self.rows_mut()[i] = unpack_hit(recb);
            self.set_place(i, if recb.len() > 43 { recb[43] } else { 0 });
        }
        self.n = keep as u16;
        self.dirty = false;
    }

    /// Start a v1 log load. Records follow with [`Log::load_v1_record`].
    pub fn begin_v1(&mut self) {
        self.n = 0;
        self.hours = [0; 24];
        self.profile = 0;
        self.dirty = false;
        for h in self.rows_mut() {
            *h = Hit::EMPTY;
        }
    }

    /// One v1 record (24 bytes) while loading. [`Log::finish_load`] sets the count afterwards.
    pub fn load_v1_record(&mut self, i: usize, b: &[u8]) {
        if i >= LOG_CAP || b.len() < 24 {
            return;
        }
        let mut h = Hit::EMPTY;
        h.freq = u32::from_le_bytes(b[0..4].try_into().unwrap());
        h.first_s = u32::from_le_bytes(b[4..8].try_into().unwrap());
        h.last_s = h.first_s;
        h.first_clock = u16::from_le_bytes(b[8..10].try_into().unwrap());
        h.last_clock = h.first_clock;
        h.rssi = i16::from_le_bytes(b[10..12].try_into().unwrap());
        h.last_rssi = h.rssi;
        h.tone = u16::from_le_bytes(b[12..14].try_into().unwrap());
        h.dtmf = b[14..22].try_into().unwrap();
        h.dtmf_n = b[22].min(8);
        h.count = 1;
        h.push_spark(h.rssi);
        self.rows_mut()[i] = h;
    }

    /// Place one saved record while loading. [`Log::finish_load`] sets the count afterwards.
    pub fn load_record(&mut self, i: usize, rec: &[u8]) {
        if i < LOG_CAP && rec.len() >= REC_V2 {
            self.rows_mut()[i] = unpack_hit(rec);
            self.set_place(i, if rec.len() > 43 { rec[43] } else { 0 });
        }
    }

    /// Finish a load that placed records with [`Log::load_record`].
    pub fn finish_load(&mut self, n: u16) {
        self.n = n.min(LOG_CAP as u16);
        self.dirty = false;
    }

    fn unpack_v1(&mut self, buf: &[u8]) {
        let n = u16::from_le_bytes([buf[4], buf[5]]) as usize;
        const V1: usize = 24;
        if n > 48 || buf.len() < 8 + n * V1 {
            return;
        }
        for i in 0..n {
            let b = &buf[8 + i * V1..8 + (i + 1) * V1];
            let mut h = Hit::EMPTY;
            h.freq = u32::from_le_bytes(b[0..4].try_into().unwrap());
            h.first_s = u32::from_le_bytes(b[4..8].try_into().unwrap());
            h.last_s = h.first_s;
            h.first_clock = u16::from_le_bytes(b[8..10].try_into().unwrap());
            h.last_clock = h.first_clock;
            h.rssi = i16::from_le_bytes(b[10..12].try_into().unwrap());
            h.last_rssi = h.rssi;
            h.tone = u16::from_le_bytes(b[12..14].try_into().unwrap());
            h.dtmf = b[14..22].try_into().unwrap();
            h.dtmf_n = b[22].min(8);
            h.count = 1;
            h.push_spark(h.rssi);
            self.rows_mut()[i] = h;
        }
        self.n = n as u16;
        self.dirty = true;
    }
}

/// One record, as the cable export reads it.
pub fn pack_record(h: &Hit, place: u8, out: &mut [u8]) {
    pack_hit(h, place, out);
}

fn pack_hit(h: &Hit, place: u8, out: &mut [u8]) {
    out[0..4].copy_from_slice(&h.freq.to_le_bytes());
    out[4..6].copy_from_slice(&h.count.to_le_bytes());
    out[6..8].copy_from_slice(&h.first_clock.to_le_bytes());
    out[8..10].copy_from_slice(&h.last_clock.to_le_bytes());
    out[10..12].copy_from_slice(&h.rssi.to_le_bytes());
    out[12..14].copy_from_slice(&h.last_rssi.to_le_bytes());
    out[14..16].copy_from_slice(&h.tone.to_le_bytes());
    out[16..20].copy_from_slice(&h.first_s.to_le_bytes());
    out[20..24].copy_from_slice(&h.last_s.to_le_bytes());
    out[24..32].copy_from_slice(&h.dtmf);
    out[32] = h.dtmf_n;
    for (i, s) in h.spark.iter().enumerate() {
        out[33 + i] = *s as u8;
    }
    out[41] = h.fresh as u8;
    if out.len() >= REC {
        out[42] = (h.gps as u8) | ((h.close as u8) << 1);
        out[44..48].copy_from_slice(&h.lat.to_le_bytes());
        out[48..52].copy_from_slice(&h.lon.to_le_bytes());
        out[43] = place;
        out[52..56].copy_from_slice(&h.open_s.to_le_bytes());
    }
}

fn unpack_hit(b: &[u8]) -> Hit {
    let mut spark = [-128i8; SPARK];
    for (i, s) in spark.iter_mut().enumerate() {
        *s = b[33 + i] as i8;
    }
    let mut h = Hit {
        freq: u32::from_le_bytes(b[0..4].try_into().unwrap()),
        count: u16::from_le_bytes(b[4..6].try_into().unwrap()).max(1),
        first_clock: u16::from_le_bytes(b[6..8].try_into().unwrap()),
        last_clock: u16::from_le_bytes(b[8..10].try_into().unwrap()),
        rssi: i16::from_le_bytes(b[10..12].try_into().unwrap()),
        last_rssi: i16::from_le_bytes(b[12..14].try_into().unwrap()),
        tone: u16::from_le_bytes(b[14..16].try_into().unwrap()),
        first_s: u32::from_le_bytes(b[16..20].try_into().unwrap()),
        last_s: u32::from_le_bytes(b[20..24].try_into().unwrap()),
        dtmf: b[24..32].try_into().unwrap(),
        dtmf_n: b[32].min(8),
        spark,
        fresh: b[41] != 0,
        lat: 0,
        lon: 0,
        gps: false,
        close: false,
        open_s: 0,
    };
    if b.len() >= REC {
        h.gps = b[42] & 1 != 0;
        h.close = b[42] & 2 != 0;
        h.lat = i32::from_le_bytes(b[44..48].try_into().unwrap());
        h.lon = i32::from_le_bytes(b[48..52].try_into().unwrap());
        h.open_s = u32::from_le_bytes(b[52..56].try_into().unwrap());
    }
    h
}

/// How many scan points the Everything sweep visits. Kept for the v1 callers.
pub fn scan_len() -> u16 {
    profile_len(Profile::Everything)
}

/// Scan point `i` of the Everything sweep.
pub fn scan_point(i: u16) -> Option<Point> {
    profile_point(Profile::Everything, i)
}

/// One of the seven NOAA weather channels, 162.400 through 162.550 MHz.
pub fn wx_freq(f: Freq10) -> bool {
    NOAA.contains(&f)
}

/// Points `profile` visits. Scan WX off leaves the seven weather channels out.
pub fn profile_len_wx(profile: Profile, scan_wx: bool) -> u16 {
    let n = profile_len(profile);
    if scan_wx || !matches!(profile, Profile::Harbor | Profile::Everything) {
        n
    } else {
        n.saturating_sub(NOAA.len() as u16)
    }
}

/// How many points `profile` visits. Counted directly: walking [`profile_point`] from 0 for every
/// index is quadratic, and the profile page asks for every length on each redraw.
pub fn profile_len(profile: Profile) -> u16 {
    let n = match profile {
        Profile::Harbor => {
            MARINE.len() as u32
                + NOAA.len() as u32
                + sweep_len(mhz(144), mhz(148), 1_500)
                + sweep_len(mhz(420), mhz(450), 2_500)
        }
        Profile::Ham => {
            sweep_len(mhz(144), mhz(148), 1_500)
                + sweep_len(mhz(222), mhz(225), 2_000)
                + sweep_len(mhz(420), mhz(450), 2_500)
                + sweep_len(mhz(50), mhz(54), 2_000)
        }
        Profile::Air => sweep_len(mhz(108), mhz(137), 2_500),
        Profile::Railroad => sweep_len(mhz(160) + 21_500, mhz(161) + 58_000, 1_500),
        Profile::Everything => {
            NOAA.len() as u32
                + MARINE.len() as u32
                + GMRS.len() as u32
                + MURS.len() as u32
                + sweep_len(mhz(144), mhz(148), 1_500)
                + sweep_len(mhz(222), mhz(225), 2_000)
                + sweep_len(mhz(420), mhz(450), 2_500)
                + sweep_len(mhz(108), mhz(137), 2_500)
                + sweep_len(mhz(50), mhz(54), 2_000)
                + ps_len(mhz(150) + 80_000, mhz(174), 1_250)
                + ps_len(mhz(450), mhz(470), 1_250)
                + sweep_len(mhz(769), mhz(775), 2_500)
                + sweep_len(mhz(799), mhz(806), 2_500)
                + sweep_len(mhz(806), mhz(824), 2_500)
                + sweep_len(mhz(851), mhz(869), 2_500)
                + sweep_len(mhz(902), mhz(928), 2_500)
        }
    };
    n as u16
}

/// Point `i` of `profile`, or none past the end.
pub fn profile_point(profile: Profile, i: u16) -> Option<Point> {
    let mut left = i as u32;
    match profile {
        Profile::Harbor => take_list(&mut left, MARINE, false)
            .or_else(|| take_list(&mut left, NOAA, false))
            .or_else(|| take_sweep(&mut left, mhz(144), mhz(148), 1_500, false))
            .or_else(|| take_sweep(&mut left, mhz(420), mhz(450), 2_500, false)),
        Profile::Ham => take_sweep(&mut left, mhz(144), mhz(148), 1_500, false)
            .or_else(|| take_sweep(&mut left, mhz(222), mhz(225), 2_000, false))
            .or_else(|| take_sweep(&mut left, mhz(420), mhz(450), 2_500, false))
            .or_else(|| take_sweep(&mut left, mhz(50), mhz(54), 2_000, false)),
        Profile::Air => take_sweep(&mut left, mhz(108), mhz(137), 2_500, true),
        Profile::Railroad => take_sweep(&mut left, mhz(160) + 21_500, mhz(161) + 58_000, 1_500, false),
        Profile::Everything => {
            if let Some(p) = take_list(&mut left, NOAA, false) {
                return Some(p);
            }
            if let Some(p) = take_list(&mut left, MARINE, false) {
                return Some(p);
            }
            if let Some(p) = take_list(&mut left, GMRS, false) {
                return Some(p);
            }
            if let Some(p) = take_list(&mut left, MURS, false) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(144), mhz(148), 1_500, false) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(222), mhz(225), 2_000, false) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(420), mhz(450), 2_500, false) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(108), mhz(137), 2_500, true) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(50), mhz(54), 2_000, false) {
                return Some(p);
            }
            if let Some(p) = take_ps(&mut left, mhz(150) + 80_000, mhz(174), 1_250) {
                return Some(p);
            }
            if let Some(p) = take_ps(&mut left, mhz(450), mhz(470), 1_250) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(769), mhz(775), 2_500, false) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(799), mhz(806), 2_500, false) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(806), mhz(824), 2_500, false) {
                return Some(p);
            }
            if let Some(p) = take_sweep(&mut left, mhz(851), mhz(869), 2_500, false) {
                return Some(p);
            }
            take_sweep(&mut left, mhz(902), mhz(928), 2_500, false)
        }
    }
}

/// Priority channels checked between sweep steps. Scan WX off drops NOAA WX1.
pub fn priority_wx(profile: Profile, scan_wx: bool) -> &'static [Freq10] {
    if scan_wx {
        return priority(profile);
    }
    const HARBOR: &[Freq10] = &[mhz(156) + 80_000, mhz(146) + 52_000, mhz(446)];
    const ALL: &[Freq10] = &[
        mhz(156) + 80_000,
        mhz(146) + 52_000,
        mhz(446),
        mhz(121) + 50_000,
    ];
    match profile {
        Profile::Harbor => HARBOR,
        Profile::Everything => ALL,
        other => priority(other),
    }
}

/// Priority channels checked between sweep steps.
pub fn priority(profile: Profile) -> &'static [Freq10] {
    const HARBOR: &[Freq10] = &[
        mhz(156) + 80_000,
        mhz(162) + 40_000,
        mhz(146) + 52_000,
        mhz(446),
    ];
    const HAM: &[Freq10] = &[
        mhz(146) + 52_000,
        mhz(446),
        mhz(223) + 50_000,
        mhz(52) + 52_500,
    ];
    const AIR: &[Freq10] = &[mhz(121) + 50_000, mhz(118), mhz(122) + 80_000];
    const RAIL: &[Freq10] = &[mhz(160) + 21_500, mhz(160) + 80_000, mhz(161) + 10_000];
    const ALL: &[Freq10] = &[
        mhz(156) + 80_000,
        mhz(162) + 40_000,
        mhz(146) + 52_000,
        mhz(446),
        mhz(121) + 50_000,
    ];
    match profile {
        Profile::Harbor => HARBOR,
        Profile::Ham => HAM,
        Profile::Air => AIR,
        Profile::Railroad => RAIL,
        Profile::Everything => ALL,
    }
}

fn take_list(left: &mut u32, list: &[Freq10], am: bool) -> Option<Point> {
    if (*left as usize) < list.len() {
        let freq = list[*left as usize];
        *left = 0;
        Some(Point { freq, am })
    } else {
        *left -= list.len() as u32;
        None
    }
}

fn sweep_len(lo: Freq10, hi: Freq10, step: Freq10) -> u32 {
    (hi - lo) / step
}

fn ps_len(lo: Freq10, hi: Freq10, step: Freq10) -> u32 {
    let mut n = 0u32;
    let mut f = lo;
    while f < hi {
        if bandplan::label(f) == "Public safety" {
            n += 1;
        }
        f += step;
    }
    n
}

fn take_sweep(left: &mut u32, lo: Freq10, hi: Freq10, step: Freq10, am: bool) -> Option<Point> {
    let n = sweep_len(lo, hi, step);
    if *left < n {
        let freq = lo + *left * step;
        *left = 0;
        Some(Point { freq, am })
    } else {
        *left -= n;
        None
    }
}

fn take_ps(left: &mut u32, lo: Freq10, hi: Freq10, step: Freq10) -> Option<Point> {
    let mut f = lo;
    while f < hi {
        if bandplan::label(f) == "Public safety" {
            if *left == 0 {
                return Some(Point { freq: f, am: false });
            }
            *left -= 1;
        }
        f += step;
    }
    None
}

const NOAA: &[Freq10] = &[
    mhz(162) + 40_000,
    mhz(162) + 42_500,
    mhz(162) + 45_000,
    mhz(162) + 47_500,
    mhz(162) + 50_000,
    mhz(162) + 52_500,
    mhz(162) + 55_000,
];

const MURS: &[Freq10] = &[
    mhz(151) + 82_000,
    mhz(151) + 88_000,
    mhz(151) + 94_000,
    mhz(154) + 57_000,
    mhz(154) + 60_000,
];

const GMRS: &[Freq10] = &[
    mhz(462) + 56_250,
    mhz(462) + 58_750,
    mhz(462) + 61_250,
    mhz(462) + 63_750,
    mhz(462) + 66_250,
    mhz(462) + 68_750,
    mhz(462) + 71_250,
    mhz(467) + 56_250,
    mhz(467) + 58_750,
    mhz(467) + 61_250,
    mhz(467) + 63_750,
    mhz(467) + 66_250,
    mhz(467) + 68_750,
    mhz(467) + 71_250,
    mhz(462) + 55_000,
    mhz(462) + 57_500,
    mhz(462) + 60_000,
    mhz(462) + 62_500,
    mhz(462) + 65_000,
    mhz(462) + 67_500,
    mhz(462) + 70_000,
    mhz(462) + 72_500,
];

/// US marine VHF channels commonly monitored (ship and shore sides).
const MARINE: &[Freq10] = &[
    mhz(156) + 5_000,
    mhz(156) + 10_000,
    mhz(156) + 15_000,
    mhz(156) + 20_000,
    mhz(156) + 25_000,
    mhz(156) + 30_000,
    mhz(156) + 35_000,
    mhz(156) + 40_000,
    mhz(156) + 45_000,
    mhz(156) + 50_000,
    mhz(156) + 55_000,
    mhz(156) + 60_000,
    mhz(156) + 65_000,
    mhz(156) + 70_000,
    mhz(156) + 75_000,
    mhz(156) + 80_000,
    mhz(156) + 85_000,
    mhz(156) + 90_000,
    mhz(156) + 95_000,
    mhz(157) + 0,
    mhz(157) + 5_000,
    mhz(157) + 10_000,
    mhz(157) + 15_000,
    mhz(157) + 20_000,
    mhz(157) + 25_000,
    mhz(157) + 30_000,
    mhz(157) + 35_000,
    mhz(157) + 40_000,
    mhz(156) + 27_500,
    mhz(156) + 32_500,
    mhz(156) + 37_500,
    mhz(156) + 42_500,
    mhz(156) + 62_500,
    mhz(156) + 67_500,
    mhz(156) + 72_500,
];

/// Scanner prefs, ignore list and the last self-test. Two copies, [`PREFS_A`] and [`PREFS_B`].
pub const PREFS_SPI: u32 = PREFS_A;
pub const PREFS_LEN: usize = 256;
pub const MAGIC_PREFS: [u8; 4] = *b"LK05";
/// Previous prefs magic, still read from the old sector or from a copy written before the checksum.
pub const MAGIC_PREFS_V3: [u8; 4] = *b"LK03";
/// Ignore-list capacity. Birdies and user ignores share it.
pub const IGNORE_CAP: usize = 24;
/// Birdie candidates kept from one search.
pub const BIRDIE_CAP: usize = 12;
/// Ignore tag: the user marked the hit.
pub const TAG_USER: u8 = 1;
/// Ignore tag: accepted from birdie search.
pub const TAG_BIRDIE: u8 = 2;
/// Default quiet step, ms.
pub const DWELL_DEFAULT: u16 = 70;
/// Default priority look, in quiet steps.
pub const PRIO_DEFAULT: u8 = 8;
/// Default margin above the learned noise floor, dB. The old fixed -120 dBm squelch is gone.
pub const SQUELCH_DEFAULT: i16 = MARGIN_DB;
/// Noise floor before any quiet sample, dBm.
pub const FLOOR_START: i16 = -120;
/// Power-cycle token written by self-test and checked on the next boot.
pub const TOKEN_ARMED: u8 = 0xA5;

/// User scanner settings, ignore list, birdie candidates and the last self-test.
#[derive(Clone, Copy, Debug)]
pub struct Prefs {
    pub dwell_ms: u16,
    pub squelch: i16,
    pub priority_every: u8,
    pub pack: u8,
    pub ignore_n: u8,
    pub ignore: [(Freq10, u8); IGNORE_CAP],
    pub birdie_n: u8,
    pub birdie: [(Freq10, i16); BIRDIE_CAP],
    /// Self-test bits: 0 BK0, 1 BK1, 2 SI4732, 3 RSSI, 4 log read/write, 5 power-cycle, 6 battery, 7 GPS.
    pub self_bits: u8,
    /// Log a GPS position with each hit when a fix is available.
    pub gps_log: bool,
    /// Close Call threshold, dBm. A step at or above this locks.
    pub cc_dbm: i16,
    /// Close Call bands: 1 ham, 2 air, 4 VHF, 8 UHF.
    pub cc_bands: u8,
    /// Close Call do-not-disturb: log without a beep or toast.
    pub cc_dnd: bool,
    /// Check Close Call between normal scan steps.
    pub cc_prio: bool,
    /// Pick the nearest label pack from a GPS fix.
    pub auto_pack: bool,
    /// Scan the seven NOAA weather channels. Off until the user turns it on.
    pub scan_wx: bool,
    /// On an analog scan hit, open the speaker. On by default.
    pub listen_hit: bool,
    /// How long Listen on hit stays after the carrier drops, ms.
    pub listen_hang_ms: u16,
    /// Listen on hit while the unattended watch is running. Default Off.
    /// A saved prefs copy from before the v10.1 migration is forced Off once, then the saved bit is kept.
    pub listen_dark: bool,
    /// Close Call listen hold after a hit, ms. 2–30 s, default 5 s.
    pub cc_hold_ms: u16,
    /// Start unattended watch after the boot countdown. Personal default on, public default off.
    pub unattended_boot: bool,
    /// Seconds on each unattended step.
    pub unattended_dwell_s: u8,
    /// Stop unattended watch at this battery percent.
    pub unattended_batt: u8,
    /// Pause between unattended steps.
    pub unattended_duty: bool,
    /// Keep the unattended screen lit and show the rotation. On by default. Screen dark Off means this stays on.
    pub unattended_screen: bool,
    /// While the unattended screen stays lit, use the low backlight. On by default, and still readable.
    pub unattended_dim: bool,
    pub self_mv: u16,
    /// [`TOKEN_ARMED`] after a self-test that is waiting for a power cycle.
    pub token: u8,
    /// True when [`TOKEN_ARMED`] was already in flash at this boot. A second self-test on the same boot does not count.
    pub cycle_seen: bool,
    pub dirty: bool,
    /// Generation written with the prefs copies. The higher valid copy wins.
    pub gen: u16,
    /// Set by the self-test screen; the store runs the log-sector check and clears it.
    pub probe: bool,
    /// 0 not run, 1 passed, 2 failed. Filled by the store.
    pub probe_rw: u8,
    pub probe_cycle: u8,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            dwell_ms: DWELL_DEFAULT,
            squelch: SQUELCH_DEFAULT,
            priority_every: PRIO_DEFAULT,
            pack: 0,
            ignore_n: 0,
            ignore: [(0, 0); IGNORE_CAP],
            birdie_n: 0,
            birdie: [(0, 0); BIRDIE_CAP],
            self_bits: 0,
            self_mv: 0,
            token: 0,
            cycle_seen: false,
            dirty: false,
            gen: 0,
            probe: false,
            probe_rw: 0,
            probe_cycle: 0,
            gps_log: true,
            cc_dbm: -60,
            cc_bands: 0b1111,
            cc_dnd: false,
            cc_prio: true,
            auto_pack: false,
            scan_wx: false,
            listen_hit: true,
            listen_hang_ms: LISTEN_HANG_DEFAULT,
            listen_dark: false,
            cc_hold_ms: crate::closecall::HOLD_DEFAULT,
            unattended_boot: !cfg!(feature = "public"),
            unattended_dwell_s: 20,
            unattended_batt: 15,
            unattended_duty: false,
            unattended_screen: true,
            unattended_dim: true,
        }
    }
}

impl Prefs {
    pub fn reset_scan(&mut self) {
        self.dwell_ms = DWELL_DEFAULT;
        self.squelch = SQUELCH_DEFAULT;
        self.gen = self.gen.wrapping_add(1);
        self.priority_every = PRIO_DEFAULT;
        self.scan_wx = false;
        self.listen_hit = true;
        self.listen_hang_ms = LISTEN_HANG_DEFAULT;
        self.dirty = true;
    }

    /// A hit Listen on hit leaves quiet: a birdie, marine DSC, APRS, or the 902-928 MHz data band.
    pub fn data_hit(&self, f: Freq10) -> bool {
        if self.birdie_at(f) || self.birdie[..self.birdie_n as usize].iter().any(|(b, _)| b.abs_diff(f) <= 500) {
            return true;
        }
        if f.abs_diff(crate::lookout5::DSC_FREQ) <= 500 || f.abs_diff(APRS_FREQ) <= 500 {
            return true;
        }
        (mhz(902)..=mhz(928)).contains(&f)
    }

    pub fn ignored(&self, f: Freq10) -> bool {
        self.ignore[..self.ignore_n as usize]
            .iter()
            .any(|(hz, _)| hz.abs_diff(f) <= 500)
    }

    pub fn birdie_at(&self, f: Freq10) -> bool {
        self.ignore[..self.ignore_n as usize]
            .iter()
            .any(|(hz, tag)| *tag == TAG_BIRDIE && hz.abs_diff(f) <= 500)
    }

    /// Add or retag an ignore. Returns false when the list is full.
    pub fn ignore_add(&mut self, f: Freq10, tag: u8) -> bool {
        if let Some(slot) = self.ignore[..self.ignore_n as usize]
            .iter_mut()
            .find(|(hz, _)| hz.abs_diff(f) <= 500)
        {
            slot.1 = tag;
            self.dirty = true;
            return true;
        }
        if self.ignore_n as usize >= IGNORE_CAP {
            return false;
        }
        self.ignore[self.ignore_n as usize] = (f, tag);
        self.ignore_n += 1;
        self.dirty = true;
        true
    }

    pub fn ignore_clear(&mut self) {
        self.ignore_n = 0;
        self.ignore = [(0, 0); IGNORE_CAP];
        self.dirty = true;
    }

    /// Drop one ignore row. Later rows move up.
    pub fn ignore_drop(&mut self, i: usize) {
        if i >= self.ignore_n as usize {
            return;
        }
        let last = self.ignore_n as usize - 1;
        for j in i..last {
            self.ignore[j] = self.ignore[j + 1];
        }
        self.ignore[last] = (0, 0);
        self.ignore_n -= 1;
        self.dirty = true;
    }

    pub fn birdie_clear(&mut self) {
        self.birdie_n = 0;
        self.birdie = [(0, 0); BIRDIE_CAP];
        let mut kept = [(0, 0); IGNORE_CAP];
        let mut n = 0u8;
        for &(freq, tag) in &self.ignore[..self.ignore_n as usize] {
            if tag != TAG_BIRDIE {
                kept[n as usize] = (freq, tag);
                n += 1;
            }
        }
        self.ignore = kept;
        self.ignore_n = n;
        self.dirty = true;
    }

    pub fn birdie_note(&mut self, f: Freq10, rssi: i16) {
        if self.birdie[..self.birdie_n as usize]
            .iter()
            .any(|(hz, _)| hz.abs_diff(f) <= 500)
        {
            return;
        }
        if (self.birdie_n as usize) < BIRDIE_CAP {
            self.birdie[self.birdie_n as usize] = (f, rssi);
            self.birdie_n += 1;
        }
    }

    pub fn pack_prefs(&self, out: &mut [u8]) {
        out[..PREFS_LEN].fill(0);
        out[..4].copy_from_slice(&MAGIC_PREFS);
        out[4..6].copy_from_slice(&self.dwell_ms.to_le_bytes());
        out[6..8].copy_from_slice(&self.squelch.to_le_bytes());
        out[8] = self.priority_every;
        out[9] = self.pack;
        out[10] = self.ignore_n;
        out[11] = self.self_bits;
        out[12..14].copy_from_slice(&self.self_mv.to_le_bytes());
        out[14] = self.token;
        for (i, &(freq, tag)) in self.ignore[..self.ignore_n as usize].iter().enumerate() {
            let at = 16 + i * 5;
            out[at..at + 4].copy_from_slice(&freq.to_le_bytes());
            out[at + 4] = tag;
        }
        out[136] = self.gps_log as u8;
        out[137..139].copy_from_slice(&self.cc_dbm.to_le_bytes());
        out[139] = self.cc_bands;
        out[140] = self.cc_dnd as u8;
        out[141] = self.cc_prio as u8;
        out[142] = self.auto_pack as u8;
        out[143] = 0xA4;
        out[144..146].copy_from_slice(&self.gen.to_le_bytes());
        // 0 is off, including a prefs copy written before Scan WX existed.
        out[146] = self.scan_wx as u8;
        // 0 is the default On, including a prefs copy written before Listen on hit existed. 2 is Off.
        out[147] = if self.listen_hit { 1 } else { 2 };
        out[148..150].copy_from_slice(&self.listen_hang_ms.to_le_bytes());
        // 0 is Off and 1 is On.
        out[150] = self.listen_dark as u8;
        out[151..153].copy_from_slice(&self.cc_hold_ms.to_le_bytes());
        // 0 is the build default, including a prefs copy written before unattended existed.
        out[153] = if self.unattended_boot { 1 } else { 2 };
        out[154] = self.unattended_dwell_s;
        out[155] = self.unattended_batt;
        out[156] = self.unattended_duty as u8;
        // 1 keeps the unattended screen lit. Screen dark On stores 0.
        out[157] = self.unattended_screen as u8;
        out[158] = self.unattended_dim as u8;
        // v10.1 migration marker. A copy without it is forced to Listen dark Off, Screen dark Off, and Dim On.
        out[159] = 0xA5;
        let crc = prefs_crc(&out[..254]);
        out[254..256].copy_from_slice(&crc.to_le_bytes());
    }

    /// True when `buf` is a prefs copy this build can use: magic `LK05` and a matching checksum, or the
    /// previous `LK03` record, which had no checksum.
    pub fn prefs_ok(buf: &[u8]) -> bool {
        if buf.len() < PREFS_LEN {
            return false;
        }
        if buf[..4] == MAGIC_PREFS_V3 {
            return true;
        }
        if buf[..4] != MAGIC_PREFS {
            return false;
        }
        let got = u16::from_le_bytes([buf[254], buf[255]]);
        got == prefs_crc(&buf[..254])
    }

    pub fn unpack_prefs(&mut self, buf: &[u8]) {
        if !Self::prefs_ok(buf) {
            return;
        }
        let dwell = u16::from_le_bytes([buf[4], buf[5]]);
        self.dwell_ms = dwell.clamp(70, 250);
        let sq = i16::from_le_bytes([buf[6], buf[7]]);
        // A margin is 6–20 dB. An older record stored an absolute squelch near -120 dBm.
        self.squelch = if (6..=20).contains(&sq) { sq } else { SQUELCH_DEFAULT };
        self.gen = u16::from_le_bytes([buf[144], buf[145]]);
        self.priority_every = buf[8].clamp(4, 32);
        self.pack = if buf[9] < crate::places::PACK_COUNT { buf[9] } else { 0 };
        let n = (buf[10] as usize).min(IGNORE_CAP);
        self.ignore_n = n as u8;
        self.self_bits = buf[11];
        self.self_mv = u16::from_le_bytes([buf[12], buf[13]]);
        self.token = buf[14];
        self.cycle_seen = self.token == TOKEN_ARMED;
        for (i, slot) in self.ignore.iter_mut().enumerate().take(n) {
            let at = 16 + i * 5;
            let freq = u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]);
            *slot = (freq, buf[at + 4]);
        }
        if buf[143] == 0xA4 {
            self.gps_log = buf[136] != 0;
            let cc = i16::from_le_bytes([buf[137], buf[138]]);
            self.cc_dbm = cc.clamp(-90, -40);
            self.cc_bands = if buf[139] == 0 { 0b1111 } else { buf[139] & 0b1111 };
            self.cc_dnd = buf[140] != 0;
            self.cc_prio = buf[141] != 0;
            self.auto_pack = buf[142] != 0;
        } else {
            self.gps_log = true;
            self.cc_dbm = -60;
            self.cc_bands = 0b1111;
            self.cc_dnd = false;
            self.cc_prio = true;
            self.auto_pack = false;
        }
        self.scan_wx = buf[146] == 1;
        self.listen_hit = buf[147] != 2;
        let hang = u16::from_le_bytes([buf[148], buf[149]]);
        self.listen_hang_ms = if (1_000..=10_000).contains(&hang) { hang } else { LISTEN_HANG_DEFAULT };
        self.listen_dark = buf[150] == 1;
        let hold = u16::from_le_bytes([buf[151], buf[152]]);
        self.cc_hold_ms = if (crate::closecall::HOLD_MIN..=crate::closecall::HOLD_MAX).contains(&hold) {
            hold
        } else {
            crate::closecall::HOLD_DEFAULT
        };
        self.unattended_boot = match buf[153] {
            1 => true,
            2 => false,
            _ => !cfg!(feature = "public"),
        };
        self.unattended_dwell_s = if (5..=120).contains(&buf[154]) { buf[154] } else { 20 };
        self.unattended_batt = if (5..=50).contains(&buf[155]) { buf[155] } else { 15 };
        self.unattended_duty = buf[156] == 1;
        self.unattended_screen = buf[157] == 1;
        self.unattended_dim = buf[158] == 1;
        // One-time v10.1 migration: the watch stays lit, Listen dark starts Off, and Dim stays readable.
        if buf[159] != 0xA5 {
            self.listen_dark = false;
            self.unattended_screen = true;
            self.unattended_dim = true;
            self.dirty = true;
        } else {
            self.dirty = false;
        }
    }
}

/// Coarse birdie-search point. 25 kHz steps across the bands the scanner can hear.
pub fn birdie_point(i: u16) -> Option<Point> {
    let mut left = i as u32;
    take_sweep(&mut left, mhz(108), mhz(137), 2_500, true)
        .or_else(|| take_sweep(&mut left, mhz(144), mhz(148), 2_500, false))
        .or_else(|| take_sweep(&mut left, mhz(156), mhz(157) + 50_000, 2_500, false))
        .or_else(|| take_list(&mut left, NOAA, false))
        .or_else(|| take_sweep(&mut left, mhz(420), mhz(450), 2_500, false))
}

/// Close Call step, 25 kHz, across the bands the user left on.
pub fn close_point(bands: u8, i: u16) -> Option<Point> {
    let bands = if bands == 0 { 0b1111 } else { bands };
    let mut left = i as u32;
    if bands & 1 != 0 {
        if let Some(p) = take_sweep(&mut left, mhz(50), mhz(54), 2_500, false)
            .or_else(|| take_sweep(&mut left, mhz(144), mhz(148), 2_500, false))
            .or_else(|| take_sweep(&mut left, mhz(222), mhz(225), 2_500, false))
            .or_else(|| take_sweep(&mut left, mhz(420), mhz(450), 2_500, false))
        {
            return Some(p);
        }
    }
    if bands & 2 != 0 {
        if let Some(p) = take_sweep(&mut left, mhz(108), mhz(137), 2_500, true) {
            return Some(p);
        }
    }
    if bands & 4 != 0 {
        if let Some(p) = take_sweep(&mut left, mhz(136), mhz(174), 2_500, false) {
            return Some(p);
        }
    }
    if bands & 8 != 0 {
        if let Some(p) = take_sweep(&mut left, mhz(400), mhz(480), 2_500, false) {
            return Some(p);
        }
    }
    None
}

pub fn close_len(bands: u8) -> u16 {
    let mut n = 0u16;
    while close_point(bands, n).is_some() {
        n += 1;
        if n == u16::MAX {
            break;
        }
    }
    n
}

/// Close Call dwell, ms. Shorter than a scan step: this mode is looking for a strong carrier, not DTMF.
pub const CC_MS: u32 = 40;

/// CRC-16/CCITT of a prefs copy, stored in the last two bytes.
pub fn prefs_crc(bytes: &[u8]) -> u16 {
    let mut c = 0xFFFFu16;
    for &b in bytes {
        c ^= (b as u16) << 8;
        for _ in 0..8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 };
        }
    }
    c
}

/// One append-only event. GPS stamps are the fix at the time of the event, or zero with the gps flag clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: u8,
    pub gps: bool,
    pub freq: Freq10,
    pub rssi: i16,
    pub tone: u16,
    pub at_s: u32,
    pub lat: i32,
    pub lon: i32,
    pub seq: u16,
    /// Bytes 24..30. v4 events leave these zero. v5 kinds store PS, PTY and flags here.
    pub extra: [u8; 6],
}

impl Event {
    pub const EMPTY: Event = Event {
        kind: 0,
        gps: false,
        freq: 0,
        rssi: 0,
        tone: 0,
        at_s: 0,
        lat: 0,
        lon: 0,
        seq: 0,
        extra: [0; 6],
    };

    pub fn pack(self, out: &mut [u8]) {
        out[..EV].fill(0);
        out[0] = self.kind;
        out[1] = self.gps as u8;
        out[2..6].copy_from_slice(&self.freq.to_le_bytes());
        out[6..8].copy_from_slice(&self.rssi.to_le_bytes());
        out[8..10].copy_from_slice(&self.tone.to_le_bytes());
        out[10..14].copy_from_slice(&self.at_s.to_le_bytes());
        out[14..18].copy_from_slice(&self.lat.to_le_bytes());
        out[18..22].copy_from_slice(&self.lon.to_le_bytes());
        out[22..24].copy_from_slice(&self.seq.to_le_bytes());
        out[24..30].copy_from_slice(&self.extra);
        let crc = prefs_crc(&out[..30]);
        out[30..32].copy_from_slice(&crc.to_le_bytes());
    }

    pub fn unpack(b: &[u8]) -> Option<Event> {
        if b.len() < EV || !(KIND_HIT..=KIND_LAST).contains(&b[0]) {
            return None;
        }
        let got = u16::from_le_bytes([b[30], b[31]]);
        if got != prefs_crc(&b[..30]) {
            return None;
        }
        Some(Event {
            kind: b[0],
            gps: b[1] != 0,
            freq: u32::from_le_bytes(b[2..6].try_into().ok()?),
            rssi: i16::from_le_bytes(b[6..8].try_into().ok()?),
            tone: u16::from_le_bytes(b[8..10].try_into().ok()?),
            at_s: u32::from_le_bytes(b[10..14].try_into().ok()?),
            lat: i32::from_le_bytes(b[14..18].try_into().ok()?),
            lon: i32::from_le_bytes(b[18..22].try_into().ok()?),
            seq: u16::from_le_bytes(b[22..24].try_into().ok()?),
            extra: b[24..30].try_into().ok()?,
        })
    }
}

fn birdie_candidate(prefs: &Prefs, f: Freq10) -> bool {
    prefs.birdie[..prefs.birdie_n as usize]
        .iter()
        .any(|&(hz, _)| hz.abs_diff(f) <= 500)
}

/// Learned noise floor. Quiet samples pull the floor; a hit is a sample above the floor plus the margin.
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    pub floor: i16,
    pub seen: bool,
}

impl Noise {
    pub const fn new() -> Self {
        Noise { floor: FLOOR_START, seen: false }
    }

    /// A quiet sample. The floor follows it slowly, the same step the Radio task uses.
    pub fn quiet(&mut self, rssi: i16) {
        if !self.seen {
            self.floor = rssi;
            self.seen = true;
        } else {
            self.floor += (rssi - self.floor) / 8;
        }
    }

    /// True when `rssi` is above the floor by more than `margin` dB.
    pub fn over(&self, rssi: i16, margin: i16) -> bool {
        let margin = if (6..=20).contains(&margin) { margin } else { MARGIN_DB };
        rssi > self.floor.saturating_add(margin)
    }
}

/// One range the Radio task's scan engine walks. A discrete channel is a range of one frequency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub lo: Freq10,
    pub hi: Freq10,
    pub step: Freq10,
    pub am: bool,
}

/// Segment `i` of `profile`, or none past the end. Scan WX off skips the NOAA channels.
pub fn profile_segment_wx(profile: Profile, i: u16, scan_wx: bool) -> Option<Segment> {
    if scan_wx {
        return profile_segment(profile, i);
    }
    let mut left = i as u32;
    match profile {
        Profile::Harbor => seg_list(&mut left, MARINE)
            .or_else(|| seg_sweep(&mut left, mhz(144), mhz(148), 1_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(420), mhz(450), 2_500, false)),
        Profile::Everything => seg_list(&mut left, MARINE)
            .or_else(|| seg_list(&mut left, GMRS))
            .or_else(|| seg_list(&mut left, MURS))
            .or_else(|| seg_sweep(&mut left, mhz(144), mhz(148), 1_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(222), mhz(225), 2_000, false))
            .or_else(|| seg_sweep(&mut left, mhz(420), mhz(450), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(108), mhz(137), 2_500, true))
            .or_else(|| seg_sweep(&mut left, mhz(50), mhz(54), 2_000, false))
            .or_else(|| seg_ps(&mut left, mhz(150) + 80_000, mhz(174), 1_250))
            .or_else(|| seg_ps(&mut left, mhz(450), mhz(470), 1_250))
            .or_else(|| seg_sweep(&mut left, mhz(769), mhz(775), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(799), mhz(806), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(806), mhz(824), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(851), mhz(869), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(902), mhz(928), 2_500, false)),
        other => profile_segment(other, i),
    }
}

/// Segment `i` of `profile`, or none past the end.
pub fn profile_segment(profile: Profile, i: u16) -> Option<Segment> {
    let mut left = i as u32;
    match profile {
        Profile::Harbor => seg_list(&mut left, MARINE)
            .or_else(|| seg_list(&mut left, NOAA))
            .or_else(|| seg_sweep(&mut left, mhz(144), mhz(148), 1_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(420), mhz(450), 2_500, false)),
        Profile::Ham => seg_sweep(&mut left, mhz(144), mhz(148), 1_500, false)
            .or_else(|| seg_sweep(&mut left, mhz(222), mhz(225), 2_000, false))
            .or_else(|| seg_sweep(&mut left, mhz(420), mhz(450), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(50), mhz(54), 2_000, false)),
        Profile::Air => seg_sweep(&mut left, mhz(108), mhz(137), 2_500, true),
        Profile::Railroad => seg_sweep(&mut left, mhz(160) + 21_500, mhz(161) + 58_000, 1_500, false),
        Profile::Everything => seg_list(&mut left, NOAA)
            .or_else(|| seg_list(&mut left, MARINE))
            .or_else(|| seg_list(&mut left, GMRS))
            .or_else(|| seg_list(&mut left, MURS))
            .or_else(|| seg_sweep(&mut left, mhz(144), mhz(148), 1_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(222), mhz(225), 2_000, false))
            .or_else(|| seg_sweep(&mut left, mhz(420), mhz(450), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(108), mhz(137), 2_500, true))
            .or_else(|| seg_sweep(&mut left, mhz(50), mhz(54), 2_000, false))
            .or_else(|| seg_ps(&mut left, mhz(150) + 80_000, mhz(174), 1_250))
            .or_else(|| seg_ps(&mut left, mhz(450), mhz(470), 1_250))
            .or_else(|| seg_sweep(&mut left, mhz(769), mhz(775), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(799), mhz(806), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(806), mhz(824), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(851), mhz(869), 2_500, false))
            .or_else(|| seg_sweep(&mut left, mhz(902), mhz(928), 2_500, false)),
    }
}

fn seg_list(left: &mut u32, list: &[Freq10]) -> Option<Segment> {
    if (*left as usize) < list.len() {
        let f = list[*left as usize];
        *left = 0;
        Some(Segment { lo: f, hi: f, step: 1, am: false })
    } else {
        *left -= list.len() as u32;
        None
    }
}

fn seg_sweep(left: &mut u32, lo: Freq10, hi: Freq10, step: Freq10, am: bool) -> Option<Segment> {
    if *left == 0 {
        // The sweep's last point is the last step strictly below `hi`, matching `sweep_len`.
        let last = lo + (sweep_len(lo, hi, step).saturating_sub(1)) * step;
        Some(Segment { lo, hi: last, step, am })
    } else {
        *left -= 1;
        None
    }
}

fn seg_ps(left: &mut u32, lo: Freq10, hi: Freq10, step: Freq10) -> Option<Segment> {
    let mut f = lo;
    while f < hi {
        if bandplan::label(f) == "Public safety" {
            if *left == 0 {
                return Some(Segment { lo: f, hi: f, step: 1, am: false });
            }
            *left -= 1;
        }
        f += step;
    }
    None
}

/// Lookout's flash regions, for the overlap test.
pub fn regions() -> [(u32, u32); 7] {
    [
        (crate::closecall::COPY_B, crate::closecall::COPY_A),
        (crate::closecall::COPY_A, crate::closecall::COPY_A + 4096),
        (crate::spots::COPY_B, crate::spots::COPY_A),
        (crate::spots::COPY_A, RING_SPI),
        (RING_SPI, RING_SPI + RING_SECTORS * 4096),
        (PREFS_B, PREFS_B + 4096),
        (PREFS_A, PREFS_A + 4096),
    ]
}

/// True when Lookout's regions sit inside the top of FREE and miss each other, calibration, and config growth.
pub fn regions_clear() -> bool {
    let rs = regions();
    if rs[0].0 < layout::FREE.start || rs[6].1 != layout::FREE.end {
        return false;
    }
    if rs[0].0 < FREE_KEEP {
        return false;
    }
    for (i, a) in rs.iter().enumerate() {
        if a.0 < layout::CALIBRATION.end && a.1 > layout::CALIBRATION.start {
            return false;
        }
        if a.0 < layout::CONFIG_FREE.end && a.1 > layout::CONFIG_FREE.start {
            return false;
        }
        if a.0 >= layout::BOOT_FONTS.start {
            return false;
        }
        for b in rs.iter().skip(i + 1) {
            if a.0 < b.1 && b.0 < a.1 {
                return false;
            }
        }
    }
    true
}

pub fn birdie_len() -> u16 {
    let mut n = 0u16;
    while birdie_point(n).is_some() {
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_covers_the_requested_bands() {
        let mut saw = [false; 9];
        let mut i = 0;
        while let Some(p) = scan_point(i) {
            let f = p.freq;
            if (mhz(144)..mhz(148)).contains(&f) {
                saw[0] = true;
            }
            if (mhz(420)..mhz(450)).contains(&f) {
                saw[1] = true;
            }
            if f == mhz(156) + 80_000 {
                saw[2] = true;
            }
            if f == mhz(162) + 40_000 {
                saw[3] = true;
            }
            if f == mhz(462) + 56_250 {
                saw[4] = true;
            }
            if f == mhz(151) + 82_000 {
                saw[5] = true;
            }
            if p.am && (mhz(118)..mhz(137)).contains(&f) {
                saw[6] = true;
            }
            if bandplan::label(f) == "Public safety" {
                saw[7] = true;
            }
            if (mhz(902)..mhz(928)).contains(&f) {
                saw[8] = true;
            }
            i += 1;
            assert!(i < 20_000, "scan list does not end");
        }
        assert!(saw.iter().all(|&s| s), "{saw:?} len {i}");
        assert_eq!(scan_len(), i);
    }

    #[test]
    fn profiles_are_shorter_than_everything_and_stay_in_band() {
        let all = profile_len(Profile::Everything);
        assert!(profile_len(Profile::Harbor) < all);
        assert!(profile_len(Profile::Ham) < all);
        assert!(profile_len(Profile::Air) < profile_len(Profile::Ham));
        assert!(profile_len(Profile::Railroad) < profile_len(Profile::Ham));
        assert_eq!(profile_point(Profile::Railroad, 0).unwrap().freq, mhz(160) + 21_500);
        let last = profile_len(Profile::Railroad) - 1;
        assert_eq!(profile_point(Profile::Railroad, last).unwrap().freq, mhz(161) + 56_500);
        assert!(profile_point(Profile::Railroad, last + 1).is_none());
        let mut i = 0;
        while let Some(p) = profile_point(Profile::Air, i) {
            assert!(p.am && (mhz(108)..mhz(137)).contains(&p.freq));
            i += 1;
        }
        assert!(priority(Profile::Harbor).contains(&(mhz(156) + 80_000)));
        // A quiet Everything pass at the 70 ms step is well under the old 27 minutes.
        assert!(all as u32 * STEP_MS < 12 * 60 * 1000);
        for p in Profile::ALL {
            let mut n = 0u16;
            while profile_point(p, n).is_some() {
                n += 1;
                assert!(n < 20_000, "profile list does not end");
            }
            assert_eq!(profile_len(p), n, "{}", p.name());
        }
    }

    #[test]
    fn strongest_peak_skips_lockouts_birdies_and_the_floor() {
        let mut log = Log::default();
        let mut prefs = Prefs::default();
        let bands = Profile::Ham.bands();
        assert!(log.note(Hit::heard(mhz(146) + 52_000, 1, 0, -80, 0, [0; 8], 0)));
        assert!(log.note(Hit::heard(mhz(146) + 94_000, 2, 0, -70, 0, [0; 8], 0)));
        assert!(log.note(Hit::heard(mhz(146) + 40_000, 3, 0, -125, 0, [0; 8], 0)));
        assert_eq!(log.strongest_peak(&prefs, bands, -120), Some((mhz(146) + 94_000, -70)));
        assert!(prefs.ignore_add(mhz(146) + 94_000, TAG_USER));
        assert_eq!(log.strongest_peak(&prefs, bands, -120), Some((mhz(146) + 52_000, -80)));
        prefs.birdie_note(mhz(146) + 52_000, -80);
        assert_eq!(log.strongest_peak(&prefs, bands, -120), None);
        prefs.ignore_clear();
        prefs.birdie_clear();
        assert_eq!(log.strongest_peak(&prefs, bands, -60), None);
    }

    #[test]
    fn ram_events_survive_the_flash_queue() {
        let mut log = Log::default();
        log.queue_v5(KIND_LORA, mhz(906) + 87_500, -70, 0, 4, false, 0, 0, [0; 6]);
        let (_, n) = log.take_pending();
        assert_eq!(n, 1);
        assert_eq!(log.ram_len(), 1);
        assert_eq!(log.ram_get(0).unwrap().kind, KIND_LORA);
    }

    #[test]
    fn ram_events_keep_the_newest_ring() {
        let mut log = Log::default();
        for i in 0..(RAM_EV as u32 + 3) {
            log.queue_v5(KIND_LORA, mhz(906) + 87_500, -70, 0, i, false, 0, 0, [0; 6]);
            let _ = log.take_pending();
        }
        assert_eq!(log.ram_len() as usize, RAM_EV);
        assert_eq!(log.ram_get(0).unwrap().at_s, 3);
        assert_eq!(log.ram_get(RAM_EV as u8 - 1).unwrap().at_s, RAM_EV as u32 + 2);
    }

    #[test]
    fn repeat_hits_count_and_keep_the_peak() {
        let mut log = Log::default();
        let hit = Hit::heard(
            mhz(146) + 52_000,
            9,
            14 * 60 + 5,
            -80,
            1000,
            *b"123#\0\0\0\0",
            4,
        );
        assert!(log.is_new(hit.freq));
        assert!(log.note(hit));
        assert!(!log.is_new(hit.freq));
        assert!(!log.note(Hit::heard(hit.freq, 20, 14 * 60 + 6, -70, 0, [0; 8], 0)));
        let row = log.get(0).unwrap();
        assert_eq!(
            (
                row.count,
                row.rssi,
                row.last_rssi,
                row.tone,
                row.first_s,
                row.last_s
            ),
            (2, -70, -70, 1000, 9, 20)
        );
        assert_eq!(log.busiest(0).unwrap().freq, hit.freq);
        assert_eq!(log.hours[14], 2);
        let mut buf = [0u8; PACK_MAX];
        let n = log.pack(&mut buf);
        let mut paged = [0u8; PACK_MAX];
        log.pack_at(0, &mut paged[..n]);
        assert_eq!(&paged[..n], &buf[..n]);
        let mut loaded = Log::default();
        loaded.unpack(&buf[..n]);
        assert_eq!(loaded.get(0).unwrap().count, 2);
        assert!(!loaded.dirty);
    }

    #[test]
    fn open_time_and_a_count_reset_survive_the_ring() {
        let mut log = Log::default();
        let freq = mhz(156) + 50_000;
        assert!(log.note(Hit::heard(freq, 4, 0xFFFF, -60, 0, [0; 8], 0)));
        log.add_open(freq, 12);
        assert!(!log.note(Hit::heard(freq, 20, 0xFFFF, -55, 0, [0; 8], 0)));
        log.add_open(freq, 21);
        let row = log.find(freq).unwrap();
        assert_eq!((row.count, row.open_s), (2, 33));
        let mut raw = [0u8; REC];
        pack_record(&row, 0, &mut raw);
        let mut loaded = Log::default();
        loaded.load_record(0, &raw);
        loaded.finish_load(1);
        assert_eq!(loaded.get(0).unwrap().open_s, 33);

        let pending = log.take_pending();
        let mut replayed = Log::default();
        for ev in pending.0.iter().take(pending.1 as usize) {
            replayed.replay(*ev);
        }
        let row = replayed.find(freq).unwrap();
        assert_eq!((row.count, row.open_s), (2, 33));

        log.reset_counts();
        let row = log.find(freq).unwrap();
        assert_eq!((row.count, row.open_s), (0, 0));
        let pending = log.take_pending();
        for ev in pending.0.iter().take(pending.1 as usize) {
            replayed.replay(*ev);
        }
        let row = replayed.find(freq).unwrap();
        assert_eq!((row.count, row.open_s), (0, 0));
        assert!(!replayed.note(Hit::heard(freq, 40, 0xFFFF, -50, 0, [0; 8], 0)));
        assert_eq!(replayed.find(freq).unwrap().count, 1);
    }

    #[test]
    fn a_v1_log_still_loads() {
        let mut buf = [0u8; 8 + 24];
        buf[..4].copy_from_slice(&MAGIC_V1);
        buf[4..6].copy_from_slice(&1u16.to_le_bytes());
        let f = mhz(146) + 52_000;
        buf[8..12].copy_from_slice(&f.to_le_bytes());
        buf[12..16].copy_from_slice(&9u32.to_le_bytes());
        buf[18..20].copy_from_slice(&(-80i16).to_le_bytes());
        let mut log = Log::default();
        log.unpack(&buf);
        let h = log.get(0).unwrap();
        assert_eq!((h.freq, h.count, h.rssi, h.first_s), (f, 1, -80, 9));
    }

    #[test]
    fn prefs_round_trip_and_ignore_birdies() {
        let mut p = Prefs {
            dwell_ms: 120,
            squelch: 12,
            pack: 3,
            gen: 4,
            ..Prefs::default()
        };
        assert!(p.ignore_add(mhz(146) + 52_000, TAG_USER));
        assert!(p.ignore_add(mhz(446), TAG_BIRDIE));
        p.birdie_note(mhz(446), -70);
        let mut buf = [0u8; PREFS_LEN];
        p.pack_prefs(&mut buf);
        let mut q = Prefs::default();
        q.unpack_prefs(&buf);
        assert_eq!((q.dwell_ms, q.squelch, q.pack, q.ignore_n, q.gen), (120, 12, 3, 2, 4));
        assert!(!q.scan_wx, "Scan WX defaults off");
        assert!(q.listen_hit && q.listen_hang_ms == LISTEN_HANG_DEFAULT);
        assert!(!Prefs::default().listen_dark, "fresh Listen dark starts Off");
        assert_eq!(q.listen_dark, p.listen_dark, "a saved Listen dark value did not round-trip");
        p.listen_dark = false;
        p.pack_prefs(&mut buf);
        q.unpack_prefs(&buf);
        assert!(!q.listen_dark, "a saved Listen dark Off did not stay Off");
        p.listen_dark = true;
        p.pack_prefs(&mut buf);
        q.unpack_prefs(&buf);
        assert!(q.listen_dark, "a saved Listen dark On did not stay On");
        assert!(q.unattended_screen && q.unattended_dim, "Screen dark starts Off and Dim starts On");
        // A prefs copy from before the v10.1 marker migrates once.
        p.listen_dark = true;
        p.unattended_screen = false;
        p.unattended_dim = false;
        p.pack_prefs(&mut buf);
        buf[150] = 1;
        buf[157] = 0;
        buf[158] = 0;
        buf[159] = 0;
        let crc = prefs_crc(&buf[..254]);
        buf[254..256].copy_from_slice(&crc.to_le_bytes());
        q.unpack_prefs(&buf);
        assert!(!q.listen_dark && q.unattended_screen && q.unattended_dim, "v10.1 migration did not light the watch");
        assert!(q.dirty, "migration did not mark prefs dirty");
        q.pack_prefs(&mut buf);
        q.unpack_prefs(&buf);
        assert!(!q.listen_dark && q.unattended_screen, "migrated prefs did not round-trip");
        assert!(q.data_hit(mhz(156) + 52_500) && q.data_hit(APRS_FREQ) && q.data_hit(mhz(906) + 87_500));
        assert!(!q.data_hit(mhz(146) + 52_000));
        p.scan_wx = true;
        p.pack_prefs(&mut buf);
        q.unpack_prefs(&buf);
        assert!(q.scan_wx);
        buf[146] = 0;
        let crc = prefs_crc(&buf[..254]);
        buf[254..256].copy_from_slice(&crc.to_le_bytes());
        q.unpack_prefs(&buf);
        assert!(!q.scan_wx, "an older prefs copy leaves Scan WX off");
        assert!(q.ignored(mhz(146) + 52_000));
        assert!(q.birdie_at(mhz(446)));
        q.birdie_clear();
        assert!(q.ignored(mhz(146) + 52_000));
        assert!(!q.birdie_at(mhz(446)));
        q.reset_scan();
        assert_eq!((q.dwell_ms, q.priority_every, q.scan_wx, q.listen_hit), (DWELL_DEFAULT, PRIO_DEFAULT, false, true));
        assert!(birdie_len() > 100);
        assert!(p.gps_log && p.cc_prio && p.cc_dbm == -60);
    }

    #[test]
    fn a_v2_record_still_loads_and_v4_keeps_gps() {
        let mut log = Log::default();
        let mut hit = Hit::heard(mhz(146) + 52_000, 9, 100, -55, 0, [0; 8], 0);
        hit.gps = true;
        hit.lat = 358_600_000;
        hit.lon = -1_208_000_000;
        hit.close = true;
        log.note(hit);
        let mut buf = [0u8; PACK_MAX];
        let n = log.pack(&mut buf);
        assert_eq!(&buf[..4], &MAGIC);
        let mut loaded = Log::default();
        loaded.unpack(&buf[..n]);
        let row = loaded.get(0).unwrap();
        assert!(row.gps && row.close);
        assert_eq!((row.lat, row.lon), (358_600_000, -1_208_000_000));

        let mut v2 = [0u8; HDR + REC_V2];
        v2[..4].copy_from_slice(&MAGIC_V2);
        v2[4..6].copy_from_slice(&1u16.to_le_bytes());
        v2[HDR..HDR + 4].copy_from_slice(&(mhz(146) + 52_000).to_le_bytes());
        v2[HDR + 4..HDR + 6].copy_from_slice(&1u16.to_le_bytes());
        v2[HDR + 10..HDR + 12].copy_from_slice(&(-80i16).to_le_bytes());
        let mut old = Log::default();
        old.unpack(&v2);
        assert_eq!(old.get(0).unwrap().rssi, -80);
        assert!(!old.get(0).unwrap().gps);
        assert!(close_len(0b0001) > 100);
        assert!(close_point(0b0010, 0).unwrap().am);
    }

    #[test]
    fn scan_spans_follow_the_busy_bands() {
        let names = |wx: bool| {
            let mut out = std::vec::Vec::new();
            for i in 0..scan_span_count(wx) {
                let s = scan_span(wx, i).unwrap();
                if out.last() != Some(&s.band) {
                    out.push(s.band);
                }
                assert!(s.lo <= s.hi && s.step > 0);
            }
            out
        };
        assert_eq!(names(false), Profile::Everything.bands_wx(false));
        assert_eq!(names(true), Profile::Everything.bands_wx(true));
        assert_eq!(scan_span(false, span_at(mhz(146) + 52_000, false).unwrap()).unwrap().band, Band::Ham2m);
        assert!(span_at(mhz(146) + 52_000, false).is_some());
    }

    #[test]
    fn lookout_regions_sit_at_the_top_of_free_and_do_not_overlap() {
        assert!(regions_clear());
        assert_eq!(PREFS_A, 0x0D_F000);
        assert_eq!(PREFS_B, 0x0D_E000);
        assert_eq!(RING_SPI, 0x0D_6000);
        const { assert!(RING_SPI > layout::FREE.start) };
        const { assert!(PREFS_A + 4096 == layout::FREE.end) };
        // The old log at the bottom of FREE is outside the new regions.
        const { assert!(LOG_SPI_OLD + LOG_SECTORS * 4096 <= crate::spots::COPY_B) };
        assert!(crate::spots::regions_clear());
    }

    #[test]
    fn a_quiet_pass_stays_under_the_learned_floor() {
        let mut noise = Noise::new();
        for i in 0..64 {
            let rssi = -118 + (i % 3) as i16;
            if !noise.over(rssi, MARGIN_DB) {
                noise.quiet(rssi);
            }
        }
        assert!(noise.seen);
        assert!(!noise.over(noise.floor, MARGIN_DB));
        assert!(!noise.over(noise.floor + MARGIN_DB, MARGIN_DB));
        assert!(noise.over(noise.floor + MARGIN_DB + 1, MARGIN_DB));
        // A carrier well above the floor is a hit. A quiet sample is not.
        assert!(noise.over(-70, MARGIN_DB));
        assert!(!noise.over(-117, MARGIN_DB));
    }

    #[test]
    fn prefs_copies_carry_a_checksum_and_events_round_trip() {
        let p = Prefs { gen: 7, squelch: 12, ..Prefs::default() };
        let mut buf = [0u8; PREFS_LEN];
        p.pack_prefs(&mut buf);
        assert!(Prefs::prefs_ok(&buf));
        buf[20] ^= 1;
        assert!(!Prefs::prefs_ok(&buf));
        let ev = Event {
            kind: KIND_HIT,
            gps: true,
            freq: mhz(146) + 52_000,
            rssi: -72,
            tone: 1000,
            at_s: 9,
            lat: 358_600_000,
            lon: -1_208_000_000,
            seq: 3,
            extra: [0; 6],
        };
        let mut raw = [0u8; EV];
        ev.pack(&mut raw);
        assert_eq!(Event::unpack(&raw), Some(ev));
        raw[4] ^= 1;
        assert!(Event::unpack(&raw).is_none());
    }

    #[test]
    fn profile_segments_cover_the_same_sweeps_as_the_point_list() {
        let mut n = 0u16;
        while let Some(seg) = profile_segment(Profile::Ham, n) {
            assert!(seg.hi >= seg.lo && seg.step > 0);
            n += 1;
        }
        assert_eq!(n, 4);
        let air = profile_segment(Profile::Air, 0).unwrap();
        assert!(air.am && air.lo == mhz(108));
    }
}
