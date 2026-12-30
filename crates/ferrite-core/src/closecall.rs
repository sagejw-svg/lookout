//! Close Call memory list. Receive only.
//!
//! Two copies sit in the unused gap of [`crate::layout::FREE`], above the old log and prefs and below the
//! location copies. They do not overlap the event ring, the prefs copies, or the locations.
//! Capacity is [`CAP`] hits. When the list is full the oldest hit is dropped.

use crate::freq::Freq10;
use crate::sigint::prefs_crc;

/// Hits kept. One 4 KB sector holds the header and this many 32-byte records.
pub const CAP: usize = 64;
/// Bytes in one packed hit.
pub const REC: usize = 32;
/// Bytes in one packed copy.
pub const LEN: usize = 4096;
/// Older copy.
pub const COPY_B: u32 = 0x0C_C000;
/// Newer copy when the generation is even.
pub const COPY_A: u32 = 0x0C_D000;
/// Magic of a Close Call copy.
pub const MAGIC: [u8; 4] = *b"LK07";
/// Default listen hold after a hit, ms.
pub const HOLD_DEFAULT: u16 = 5_000;
/// Shortest settable hold, ms.
pub const HOLD_MIN: u16 = 2_000;
/// Longest settable hold, ms.
pub const HOLD_MAX: u16 = 30_000;

const HEAD: usize = 16;

/// One saved Close Call hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub freq: Freq10,
    pub tone: u16,
    pub rssi: i16,
    /// Seconds since boot when the hit was saved.
    pub time_s: u32,
    pub mode: u8,
    pub label: [u8; 16],
    pub label_n: u8,
}

impl Hit {
    pub const EMPTY: Hit = Hit { freq: 0, tone: 0, rssi: 0, time_s: 0, mode: 0, label: [0; 16], label_n: 0 };

    pub fn label(&self) -> &[u8] {
        &self.label[..self.label_n as usize]
    }
}

/// The list in RAM. The store loads and saves it.
#[derive(Clone, Copy)]
pub struct Book {
    pub n: u8,
    pub hits: [Hit; CAP],
    pub gen: u16,
    pub dirty: bool,
}

impl Book {
    pub const fn new() -> Self {
        Book { n: 0, hits: [Hit::EMPTY; CAP], gen: 0, dirty: false }
    }

    /// Save or refresh a hit. The same frequency updates the existing row. A full list drops the oldest.
    pub fn note(&mut self, mut hit: Hit) {
        if hit.freq == 0 {
            return;
        }
        hit.label_n = hit.label_n.min(16);
        if let Some(slot) = self.hits[..self.n as usize].iter_mut().find(|h| h.freq.abs_diff(hit.freq) <= 500) {
            if hit.tone == 0 {
                hit.tone = slot.tone;
            }
            *slot = hit;
            self.dirty = true;
            return;
        }
        if self.n as usize >= CAP {
            self.hits.copy_within(1..CAP, 0);
            self.n = (CAP - 1) as u8;
        }
        self.hits[self.n as usize] = hit;
        self.n += 1;
        self.dirty = true;
    }

    pub fn get(&self, i: usize) -> Option<Hit> {
        (i < self.n as usize).then_some(self.hits[i])
    }
}

static mut BOOK: Book = Book::new();

/// The live list.
pub fn book() -> &'static Book {
    // SAFETY: the UI task is the only writer, and readers on that task do not overlap a write.
    unsafe { &*core::ptr::addr_of!(BOOK) }
}

/// Mutable list.
pub fn book_mut() -> &'static mut Book {
    // SAFETY: see [`book`].
    unsafe { &mut *core::ptr::addr_of_mut!(BOOK) }
}

/// Replace the list, as a flash load does.
pub fn load(b: Book) {
    *book_mut() = b;
}

/// Pack one copy. The last two bytes are the CRC.
pub fn pack(b: &Book, out: &mut [u8]) {
    out[..LEN].fill(0);
    out[..4].copy_from_slice(&MAGIC);
    out[4..6].copy_from_slice(&b.gen.to_le_bytes());
    out[6] = b.n.min(CAP as u8);
    for (i, h) in b.hits.iter().enumerate().take(b.n as usize) {
        let at = HEAD + i * REC;
        let h = *h;
        out[at..at + 4].copy_from_slice(&h.freq.to_le_bytes());
        out[at + 4..at + 6].copy_from_slice(&h.tone.to_le_bytes());
        out[at + 6..at + 8].copy_from_slice(&h.rssi.to_le_bytes());
        out[at + 8..at + 12].copy_from_slice(&h.time_s.to_le_bytes());
        out[at + 12] = h.mode;
        out[at + 13] = h.label_n.min(16);
        out[at + 14..at + 30].copy_from_slice(&h.label);
    }
    let crc = prefs_crc(&out[..LEN - 2]);
    out[LEN - 2..].copy_from_slice(&crc.to_le_bytes());
}

/// True when `buf` is a Close Call copy this build can use.
pub fn ok(buf: &[u8]) -> bool {
    if buf.len() < LEN || buf[..4] != MAGIC {
        return false;
    }
    let got = u16::from_le_bytes([buf[LEN - 2], buf[LEN - 1]]);
    got == prefs_crc(&buf[..LEN - 2]) && buf[6] as usize <= CAP
}

/// Read a packed copy into a book.
pub fn unpack(buf: &[u8]) -> Option<Book> {
    if !ok(buf) {
        return None;
    }
    let mut b = Book::new();
    b.gen = u16::from_le_bytes([buf[4], buf[5]]);
    b.n = buf[6];
    for (i, slot) in b.hits.iter_mut().enumerate().take(b.n as usize) {
        let at = HEAD + i * REC;
        let mut label = [0u8; 16];
        label.copy_from_slice(&buf[at + 14..at + 30]);
        *slot = Hit {
            freq: u32::from_le_bytes(buf[at..at + 4].try_into().ok()?),
            tone: u16::from_le_bytes(buf[at + 4..at + 6].try_into().ok()?),
            rssi: i16::from_le_bytes(buf[at + 6..at + 8].try_into().ok()?),
            time_s: u32::from_le_bytes(buf[at + 8..at + 12].try_into().ok()?),
            mode: buf[at + 12],
            label_n: buf[at + 13].min(16),
            label,
        };
    }
    Some(b)
}

/// True when the Close Call copies miss the old log, the locations, the ring, and the prefs.
pub fn regions_clear() -> bool {
    let old_end = crate::sigint::PREFS_SPI_OLD + 4096;
    COPY_B >= old_end
        && COPY_A == COPY_B + 4096
        && COPY_A + 4096 <= crate::spots::COPY_B
        && crate::sigint::regions_clear()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_list_drops_the_oldest_and_the_same_frequency_updates() {
        let mut b = Book::new();
        for i in 0..CAP as u32 {
            b.note(Hit { freq: 14_000_000 + i * 1_000, ..Hit::EMPTY });
        }
        assert_eq!(b.n as usize, CAP);
        let first = b.hits[0].freq;
        b.note(Hit { freq: 15_000_000, rssi: -40, ..Hit::EMPTY });
        assert_eq!(b.n as usize, CAP);
        assert_ne!(b.hits[0].freq, first);
        assert_eq!(b.hits[CAP - 1].freq, 15_000_000);
        b.note(Hit { freq: 15_000_000, tone: 1000, rssi: -35, ..Hit::EMPTY });
        assert_eq!(b.n as usize, CAP);
        assert_eq!(b.hits[CAP - 1].tone, 1000);
        let mut buf = [0u8; LEN];
        pack(&b, &mut buf);
        let back = unpack(&buf).unwrap();
        assert_eq!(back.n, b.n);
        assert_eq!(back.hits[CAP - 1].tone, 1000);
        assert!(regions_clear());
    }
}
