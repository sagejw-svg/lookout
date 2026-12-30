//! User locations for the activity scanner. Built-in packs stay in [`crate::places`] and are read-only.
//! A user location can be copied from a preset and then edited.
//!
//! Flash: two copies of [`LEN`] bytes, [`COPY_B`] then [`COPY_A`], immediately below the event ring.
//! The ring, the prefs copies and magic `LK05` stay where they are.

use crate::freq::Freq10;
use crate::places;
use crate::sigint::{prefs_crc, RING_SPI};

/// User locations kept.
pub const CAP: usize = 8;
/// Labels in one location. The largest built-in pack has 30, so a copy fits.
pub const LABEL_CAP: usize = 32;
/// Location name, bytes.
pub const NAME: usize = 16;
/// Label text, bytes.
pub const TEXT: usize = 16;
/// Bytes of one packed copy.
pub const LEN: usize = 8192;
/// Sectors in one copy.
pub const SECTORS: u32 = 2;
/// Copy B, the older slot when the generation is even.
pub const COPY_B: u32 = RING_SPI - SECTORS * 2 * 4096;
/// Copy A.
pub const COPY_A: u32 = RING_SPI - SECTORS * 4096;
/// Magic of a locations copy.
pub const MAGIC: [u8; 4] = *b"LK06";
/// Pack id of the first user location. Ids `USER0..USER0+CAP` are user locations.
pub const USER0: u8 = 7;
/// Picker: labels off.
pub const MODE_OFF: u8 = 0;
/// Picker: the pack in prefs, chosen by hand.
pub const MODE_MANUAL: u8 = 1;
/// Picker: a location is used while the GPS fix is inside its radius.
pub const MODE_AUTO: u8 = 2;
/// Picker: every preset and every user location.
pub const MODE_ALL: u8 = 3;

const HEAD: usize = 16;
/// Frequency, length, and [`TEXT`] label bytes.
const LAB: usize = 4 + 1 + TEXT;
const LOC: usize = 32 + LABEL_CAP * LAB;

/// One frequency label.
#[derive(Clone, Copy)]
pub struct Label {
    pub freq: Freq10,
    pub text: [u8; TEXT],
    pub n: u8,
}

impl Label {
    pub const EMPTY: Label = Label { freq: 0, text: [0; TEXT], n: 0 };

    pub fn text(&self) -> &[u8] {
        &self.text[..self.n as usize]
    }
}

/// One user location.
#[derive(Clone, Copy)]
pub struct Spot {
    pub used: bool,
    pub name: [u8; NAME],
    pub name_n: u8,
    pub lat: i32,
    pub lon: i32,
    pub radius_m: u32,
    pub label_n: u8,
    /// Host and simulator keep every label in RAM. The radio keeps one location's labels in a cache.
    #[cfg(not(target_os = "none"))]
    pub labels: [Label; LABEL_CAP],
}

impl Spot {
    pub const EMPTY: Spot = Spot {
        used: false,
        name: [0; NAME],
        name_n: 0,
        lat: 0,
        lon: 0,
        radius_m: 25_000,
        label_n: 0,
        #[cfg(not(target_os = "none"))]
        labels: [Label::EMPTY; LABEL_CAP],
    };

    pub fn name(&self) -> &[u8] {
        &self.name[..self.name_n as usize]
    }

    pub fn set_name(&mut self, s: &[u8]) {
        self.name = [0; NAME];
        let n = s.len().min(NAME);
        self.name[..n].copy_from_slice(&s[..n]);
        self.name_n = n as u8;
    }
}

/// The locations in RAM. Lives in a static: too big for the UI task's stack.
#[derive(Clone, Copy)]
pub struct Book {
    pub gen: u16,
    pub mode: u8,
    pub dirty: bool,
    pub spots: [Spot; CAP],
}

impl Book {
    pub const EMPTY: Book = Book { gen: 0, mode: MODE_MANUAL, dirty: false, spots: [Spot::EMPTY; CAP] };

    pub fn count(&self) -> u8 {
        self.spots.iter().filter(|s| s.used).count() as u8
    }

    /// First free slot, or none.
    pub fn free(&self) -> Option<usize> {
        self.spots.iter().position(|s| !s.used)
    }

    /// Copy a built-in pack into a free slot. The preset itself is not changed.
    pub fn copy_preset(&mut self, pack: u8) -> Option<usize> {
        #[cfg(target_os = "none")]
        if self.dirty && unsafe { CACHE_SLOT } != 0xFF && !unsafe { SAVE_FAILED } {
            return None;
        }
        let i = self.free()?;
        let name = places::pack_name(pack);
        if name.is_empty() || pack == 0 || pack == places::PACK_ALL {
            return None;
        }
        let (lat, lon) = places::pack_center(pack)?;
        let mut spot = Spot::EMPTY;
        spot.used = true;
        spot.set_name(name.as_bytes());
        spot.lat = lat;
        spot.lon = lon;
        spot.radius_m = places::pack_radius(pack);
        let mut rows = [(0u32, ""); LABEL_CAP];
        let mut n = 0usize;
        for (freq, text) in places::pack_rows(pack) {
            if n == LABEL_CAP {
                break;
            }
            rows[n] = (*freq, *text);
            n += 1;
        }
        spot.label_n = n as u8;
        #[cfg(not(target_os = "none"))]
        for (k, (freq, text)) in rows[..n].iter().enumerate() {
            let mut lab = Label::EMPTY;
            lab.freq = *freq;
            let tn = text.len().min(TEXT);
            lab.text[..tn].copy_from_slice(&text.as_bytes()[..tn]);
            lab.n = tn as u8;
            spot.labels[k] = lab;
        }
        self.spots[i] = spot;
        self.dirty = true;
        #[cfg(target_os = "none")]
        {
            unsafe {
                CACHE = [[0; LAB]; LABEL_CAP];
                for (k, (freq, text)) in rows[..n].iter().enumerate() {
                    let mut lab = Label::EMPTY;
                    lab.freq = *freq;
                    let tn = text.len().min(TEXT);
                    lab.text[..tn].copy_from_slice(&text.as_bytes()[..tn]);
                    lab.n = tn as u8;
                    cache_put(k, lab);
                }
                CACHE_SLOT = i as u8;
            }
        }
        Some(i)
    }
}

/// The book. Only the UI task, the simulator and the host tests touch it.
static mut BOOK: Book = Book::EMPTY;

/// Radio label cache: one location's labels, loaded from flash or being edited.
#[cfg(target_os = "none")]
static mut CACHE: [[u8; LAB]; LABEL_CAP] = [[0; LAB]; LABEL_CAP];
#[cfg(target_os = "none")]
static mut CACHE_SLOT: u8 = 0xFF;
#[cfg(target_os = "none")]
static mut FLASH_BASE: u32 = 0;
#[cfg(target_os = "none")]
static mut FLASH_READ: Option<fn(u32, &mut [u8]) -> bool> = None;
/// Last locations save was refused. Bring-up always refuses, so a later edit may replace the cache.
#[cfg(target_os = "none")]
static mut SAVE_FAILED: bool = false;

/// Radio: flash read used to fetch labels that are not in the cache.
#[cfg(target_os = "none")]
pub fn set_flash(base: u32, read: fn(u32, &mut [u8]) -> bool) {
    unsafe {
        FLASH_BASE = base;
        FLASH_READ = Some(read);
    }
}

/// Radio: the store reports whether the last locations save stuck.
#[cfg(target_os = "none")]
pub fn note_save(ok: bool) {
    unsafe { SAVE_FAILED = !ok }
}

fn label_at(s: &Spot, slot: usize, idx: usize) -> Label {
    #[cfg(not(target_os = "none"))]
    {
        let _ = slot;
        s.labels.get(idx).copied().unwrap_or(Label::EMPTY)
    }
    #[cfg(target_os = "none")]
    {
        let _ = s;
        radio_label(slot, idx)
    }
}

/// One label of a user location.
pub fn label_get(slot: usize, idx: usize) -> Label {
    let Some(s) = book().spots.get(slot) else { return Label::EMPTY };
    if idx >= s.label_n as usize {
        return Label::EMPTY;
    }
    label_at(s, slot, idx)
}

/// Replace one label. The location must already be used.
/// False when the radio is still saving another location's labels.
pub fn label_put(slot: usize, idx: usize, lab: Label) -> bool {
    if slot >= CAP || idx >= LABEL_CAP {
        return false;
    }
    #[cfg(not(target_os = "none"))]
    {
        let b = book_mut();
        if let Some(s) = b.spots.get_mut(slot).filter(|s| s.used) {
            s.labels[idx] = lab;
            if idx as u8 >= s.label_n {
                s.label_n = idx as u8 + 1;
            }
            b.dirty = true;
        }
        true
    }
    #[cfg(target_os = "none")]
    {
        if !radio_hold(slot) {
            return false;
        }
        cache_put(idx, lab);
        let b = book_mut();
        if let Some(s) = b.spots.get_mut(slot).filter(|s| s.used) {
            if idx as u8 >= s.label_n {
                s.label_n = idx as u8 + 1;
            }
            b.dirty = true;
        }
        true
    }
}

/// Drop label `idx` and close the gap.
pub fn label_drop(slot: usize, idx: usize) {
    let n = book().spots.get(slot).map(|s| s.label_n as usize).unwrap_or(0);
    if idx >= n {
        return;
    }
    for i in idx..n.saturating_sub(1) {
        let next = label_get(slot, i + 1);
        label_put(slot, i, next);
    }
    label_put(slot, n - 1, Label::EMPTY);
    if let Some(s) = book_mut().spots.get_mut(slot) {
        s.label_n = (n - 1) as u8;
        book_mut().dirty = true;
    }
}

#[cfg(target_os = "none")]
fn radio_hold(slot: usize) -> bool {
    let cur = unsafe { CACHE_SLOT };
    if cur == slot as u8 {
        return true;
    }
    // Unsaved labels stay in the cache until the store writer saves them.
    // The UI task must not wait on flash (SAFE-8.6).
    if book().dirty && cur != 0xFF && !unsafe { SAVE_FAILED } {
        return false;
    }
    radio_load(slot);
    true
}

#[cfg(target_os = "none")]
fn radio_load(slot: usize) {
    unsafe {
        let cache = &mut *core::ptr::addr_of_mut!(CACHE);
        *cache = [[0; LAB]; LABEL_CAP];
        CACHE_SLOT = slot as u8;
        let Some(read) = FLASH_READ else { return };
        let n = book().spots.get(slot).map(|s| s.label_n as usize).unwrap_or(0);
        let base = FLASH_BASE + HEAD as u32 + (slot as u32) * LOC as u32 + 32;
        for (i, slot_raw) in cache.iter_mut().enumerate().take(n.min(LABEL_CAP)) {
            let mut raw = [0u8; LAB];
            if read(base + (i * LAB) as u32, &mut raw) {
                *slot_raw = raw;
            }
        }
    }
}

#[cfg(target_os = "none")]
fn radio_label(slot: usize, idx: usize) -> Label {
    unsafe {
        if CACHE_SLOT == slot as u8 {
            return cache_get(idx);
        }
        if book().dirty && CACHE_SLOT != 0xFF {
            // Dirty cache belongs to another slot. Read this one from flash.
            let Some(read) = FLASH_READ else { return Label::EMPTY };
            let mut raw = [0u8; LAB];
            let base = FLASH_BASE + HEAD as u32 + (slot as u32) * LOC as u32 + 32 + (idx * LAB) as u32;
            if !read(base, &mut raw) {
                return Label::EMPTY;
            }
            let mut lab = Label::EMPTY;
            lab.freq = u32::from_le_bytes(raw[0..4].try_into().unwrap());
            lab.n = raw[4].min(TEXT as u8);
            lab.text.copy_from_slice(&raw[5..5 + TEXT]);
            return lab;
        }
    }
    radio_load(slot);
    cache_get(idx)
}

#[cfg(target_os = "none")]
fn cache_get(idx: usize) -> Label {
    let raw = unsafe { CACHE[idx] };
    let mut lab = Label::EMPTY;
    lab.freq = u32::from_le_bytes(raw[0..4].try_into().unwrap());
    lab.n = raw[4].min(TEXT as u8);
    lab.text.copy_from_slice(&raw[5..5 + TEXT]);
    lab
}

#[cfg(target_os = "none")]
fn cache_put(idx: usize, lab: Label) {
    let mut raw = [0u8; LAB];
    raw[0..4].copy_from_slice(&lab.freq.to_le_bytes());
    raw[4] = lab.n.min(TEXT as u8);
    raw[5..5 + TEXT].copy_from_slice(&lab.text);
    unsafe { CACHE[idx] = raw };
}

/// Labels the store should write for `slot`. Radio uses the cache when it holds that slot.
pub fn labels_for_save(slot: usize, idx: usize) -> Label {
    label_get(slot, idx)
}

/// After a successful save the radio cache is clean.
pub fn saved() {
    #[cfg(target_os = "none")]
    let _ = ();
}

/// Shared book.
pub fn book() -> &'static Book {
    // SAFETY: the UI task is the only writer, and readers on that task do not overlap a write.
    unsafe { &*core::ptr::addr_of!(BOOK) }
}

/// Mutable book.
pub fn book_mut() -> &'static mut Book {
    // SAFETY: see [`book`].
    unsafe { &mut *core::ptr::addr_of_mut!(BOOK) }
}

/// Replace the book, as a flash load does.
pub fn load(b: Book) {
    *book_mut() = b;
}

/// Name of the active pack id, presets and user locations.
pub fn active_name(pack: u8) -> &'static str {
    if pack >= USER0 {
        let i = (pack - USER0) as usize;
        let b = book();
        if i < CAP && b.spots[i].used {
            // The name is not 'static. Callers that need the bytes use [`active_bytes`].
            return "Location";
        }
        return "Labels off";
    }
    places::pack_name(pack)
}

/// Active location name bytes. Preset names are copied into `out`.
pub fn active_bytes(pack: u8, out: &mut [u8; NAME]) -> &[u8] {
    if pack >= USER0 {
        let i = (pack - USER0) as usize;
        let b = book();
        if i < CAP && b.spots[i].used {
            let n = b.spots[i].name_n as usize;
            out[..n].copy_from_slice(&b.spots[i].name[..n]);
            return &out[..n];
        }
        return b"Labels off";
    }
    let n = places::pack_name(pack).as_bytes();
    let k = n.len().min(NAME);
    out[..k].copy_from_slice(&n[..k]);
    &out[..k]
}

/// A user or preset label for `f` under pack id `pack`.
pub fn label(pack: u8, f: Freq10) -> Option<LabelText> {
    if pack == places::PACK_ALL {
        if let Some(t) = places::label(places::PACK_ALL, f) {
            return Some(LabelText::preset(t));
        }
        for (slot, s) in book().spots.iter().enumerate().filter(|(_, s)| s.used) {
            if let Some(t) = spot_label(slot, s, f) {
                return Some(t);
            }
        }
        return None;
    }
    if pack >= USER0 {
        let i = (pack - USER0) as usize;
        let b = book();
        if i < CAP && b.spots[i].used {
            return spot_label(i, &b.spots[i], f);
        }
        return None;
    }
    places::label(pack, f).map(LabelText::preset)
}

fn spot_label(slot: usize, s: &Spot, f: Freq10) -> Option<LabelText> {
    (0..s.label_n as usize).find_map(|i| {
        let l = label_at(s, slot, i);
        (l.freq.abs_diff(f) <= 250).then(|| LabelText::user(l.text()))
    })
}

/// Label text, preset or user.
#[derive(Clone, Copy)]
pub struct LabelText {
    buf: [u8; TEXT],
    n: u8,
    preset: Option<&'static str>,
}

impl LabelText {
    fn preset(s: &'static str) -> Self {
        LabelText { buf: [0; TEXT], n: 0, preset: Some(s) }
    }
    fn user(s: &[u8]) -> Self {
        let mut buf = [0; TEXT];
        let n = s.len().min(TEXT);
        buf[..n].copy_from_slice(&s[..n]);
        LabelText { buf, n: n as u8, preset: None }
    }
    pub fn as_bytes(&self) -> &[u8] {
        match self.preset {
            Some(s) => s.as_bytes(),
            None => &self.buf[..self.n as usize],
        }
    }
}

/// Pack to use for a GPS fix. Auto picks the nearest location whose radius contains the fix.
/// Outside every radius, labels go off.
pub fn auto_pack(lat: i32, lon: i32) -> u8 {
    let mut best = (0u8, u32::MAX);
    for pack in 1..=5 {
        if !places::preset_present(pack) {
            continue;
        }
        let Some((plat, plon)) = places::pack_center(pack) else { continue };
        let (m, _) = places::dist_bearing(lat, lon, plat, plon);
        if m <= places::pack_radius(pack) && m < best.1 {
            best = (pack, m);
        }
    }
    for (i, s) in book().spots.iter().enumerate() {
        if !s.used {
            continue;
        }
        let (m, _) = places::dist_bearing(lat, lon, s.lat, s.lon);
        if m <= s.radius_m && m < best.1 {
            best = (USER0 + i as u8, m);
        }
    }
    best.0
}

/// True when the two copies and the ring, prefs and old log do not overlap.
pub fn regions_clear() -> bool {
    let loc_b = (COPY_B, COPY_B + SECTORS * 4096);
    let loc_a = (COPY_A, COPY_A + SECTORS * 4096);
    loc_b.1 == loc_a.0
        && loc_a.1 == RING_SPI
        && loc_b.0 >= crate::layout::FREE.start
        && crate::closecall::COPY_A + 4096 <= COPY_B
        && crate::sigint::regions_clear()
        && crate::closecall::regions_clear()
}

/// Byte `i` of the packed copy. `i` past [`LEN`] reads as 0xFF. CRC bytes read as 0 here; the writer fills them.
pub fn packed_byte(b: &Book, i: usize) -> u8 {
    if i >= LEN - 2 {
        return 0;
    }
    if i < 4 {
        return MAGIC[i];
    }
    if i < 6 {
        return b.gen.to_le_bytes()[i - 4];
    }
    if i == 6 {
        return b.mode.min(MODE_ALL);
    }
    if i == 7 {
        return b.count();
    }
    if i < HEAD {
        return 0;
    }
    let rel = i - HEAD;
    let slot = rel / LOC;
    if slot >= CAP {
        return 0;
    }
    let at = rel % LOC;
    let s = &b.spots[slot];
    if !s.used {
        return 0;
    }
    match at {
        0 => 1,
        1 => s.name_n.min(NAME as u8),
        2..=17 => s.name[at - 2],
        18..=21 => s.lat.to_le_bytes()[at - 18],
        22..=25 => s.lon.to_le_bytes()[at - 22],
        26..=29 => s.radius_m.to_le_bytes()[at - 26],
        30 => s.label_n.min(LABEL_CAP as u8),
        31 => 0,
        _ => {
            let li = (at - 32) / LAB;
            let lb = (at - 32) % LAB;
            if li >= s.label_n as usize {
                return 0;
            }
            let lab = label_at(s, slot, li);
            match lb {
                0..=3 => lab.freq.to_le_bytes()[lb],
                4 => lab.n.min(TEXT as u8),
                _ => lab.text[lb - 5],
            }
        }
    }
}

/// Fill `out` from packed offset `off`.
pub fn packed_slice(b: &Book, off: usize, out: &mut [u8]) {
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = packed_byte(b, off + i);
    }
}

/// Load one location header. Labels are filled separately on the host.
pub fn load_spot_header(slot: usize, raw: &[u8]) {
    if slot >= CAP || raw.len() < 32 {
        return;
    }
    book_mut().spots[slot] = unpack_spot_header(raw);
}

/// Host: store one label read from flash, without marking the book dirty.
pub fn label_load(slot: usize, idx: usize, lab: Label) {
    #[cfg(not(target_os = "none"))]
    if let Some(s) = book_mut().spots.get_mut(slot) {
        if idx < LABEL_CAP {
            s.labels[idx] = lab;
        }
    }
    #[cfg(target_os = "none")]
    {
        let _ = (slot, idx, lab);
    }
}

/// Bytes of one packed location record.
pub const LOC_LEN: usize = LOC;
/// Bytes of the packed header.
pub const HEAD_LEN: usize = HEAD;
/// Bytes of one packed label.
pub const LAB_LEN: usize = LAB;

/// Pack the book into `out` ([`LEN`] bytes).
pub fn pack(b: &Book, out: &mut [u8]) {
    out[..LEN].fill(0);
    out[..4].copy_from_slice(&MAGIC);
    out[4..6].copy_from_slice(&b.gen.to_le_bytes());
    out[6] = b.mode.min(MODE_ALL);
    out[7] = b.count();
    for (i, s) in b.spots.iter().enumerate() {
        let at = HEAD + i * LOC;
        pack_spot(i, s, &mut out[at..at + LOC]);
    }
    let crc = prefs_crc(&out[..LEN - 2]);
    out[LEN - 2..].copy_from_slice(&crc.to_le_bytes());
}

fn pack_spot(slot: usize, s: &Spot, out: &mut [u8]) {
    out.fill(0);
    if !s.used {
        return;
    }
    out[0] = 1;
    out[1] = s.name_n.min(NAME as u8);
    out[2..2 + NAME].copy_from_slice(&s.name);
    out[18..22].copy_from_slice(&s.lat.to_le_bytes());
    out[22..26].copy_from_slice(&s.lon.to_le_bytes());
    out[26..30].copy_from_slice(&s.radius_m.to_le_bytes());
    out[30] = s.label_n.min(LABEL_CAP as u8);
    for i in 0..s.label_n as usize {
        let l = label_at(s, slot, i);
        let at = 32 + i * LAB;
        out[at..at + 4].copy_from_slice(&l.freq.to_le_bytes());
        out[at + 4] = l.n.min(TEXT as u8);
        out[at + 5..at + 5 + TEXT].copy_from_slice(&l.text);
    }
}

/// True when `buf` is a whole locations copy.
pub fn ok(buf: &[u8]) -> bool {
    if buf.len() < LEN || buf[..4] != MAGIC {
        return false;
    }
    let got = u16::from_le_bytes([buf[LEN - 2], buf[LEN - 1]]);
    got == prefs_crc(&buf[..LEN - 2])
}

/// Unpack a copy into `b`. A bad copy leaves `b` empty.
pub fn unpack_into(buf: &[u8], b: &mut Book) {
    *b = Book::EMPTY;
    if !ok(buf) {
        return;
    }
    b.gen = u16::from_le_bytes([buf[4], buf[5]]);
    b.mode = buf[6].min(MODE_ALL);
    for (i, spot) in b.spots.iter_mut().enumerate() {
        let at = HEAD + i * LOC;
        *spot = unpack_spot(&buf[at..at + LOC]);
    }
}

/// Unpack a copy. A bad copy is an empty book. Host tests only: the book is large for the radio stack.
pub fn unpack(buf: &[u8]) -> Book {
    let mut b = Book::EMPTY;
    unpack_into(buf, &mut b);
    b
}

fn unpack_spot_header(raw: &[u8]) -> Spot {
    let mut s = Spot::EMPTY;
    if raw[0] != 1 {
        return s;
    }
    s.used = true;
    s.name_n = raw[1].min(NAME as u8);
    s.name.copy_from_slice(&raw[2..2 + NAME]);
    s.lat = i32::from_le_bytes(raw[18..22].try_into().unwrap());
    s.lon = i32::from_le_bytes(raw[22..26].try_into().unwrap());
    s.radius_m = u32::from_le_bytes(raw[26..30].try_into().unwrap());
    s.label_n = raw[30].min(LABEL_CAP as u8);
    s
}

fn unpack_spot(raw: &[u8]) -> Spot {
    let s = unpack_spot_header(raw);
    #[cfg(not(target_os = "none"))]
    let mut s = s;
    #[cfg(not(target_os = "none"))]
    for i in 0..s.label_n as usize {
        let at = 32 + i * LAB;
        s.labels[i].freq = u32::from_le_bytes(raw[at..at + 4].try_into().unwrap());
        s.labels[i].n = raw[at + 4].min(TEXT as u8);
        s.labels[i].text.copy_from_slice(&raw[at + 5..at + 5 + TEXT]);
    }
    s
}

/// Packed size of one location record on the link: used, name, lat, lon, radius, label count.
pub const LINK_SPOT: usize = 1 + 1 + NAME + 4 + 4 + 4 + 1;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freq::mhz;

    #[test]
    fn copies_sit_below_the_ring_and_do_not_overlap() {
        assert!(regions_clear());
        assert_eq!(COPY_B, 0x0D_2000);
        assert_eq!(COPY_A, 0x0D_4000);
        assert_eq!(RING_SPI, 0x0D_6000);
        assert_eq!(crate::sigint::PREFS_B, 0x0D_E000);
        assert_eq!(crate::sigint::PREFS_A, 0x0D_F000);
        const { assert!(HEAD + CAP * LOC + 2 <= LEN) };
        const { assert!(LABEL_CAP >= 30) };
    }

    #[test]
    fn a_copied_preset_round_trips_and_a_flipped_bit_is_refused() {
        let mut b = Book::EMPTY;
        let i = b.copy_preset(1).expect("slot");
        assert_eq!(b.spots[i].name(), b"San Diego");
        assert!(b.spots[i].label_n >= 8);
        b.spots[i].set_name(b"Harbor");
        b.gen = 3;
        let mut raw = [0u8; LEN];
        pack(&b, &mut raw);
        let back = unpack(&raw);
        assert_eq!(back.spots[i].name(), b"Harbor");
        assert_eq!(back.spots[i].labels[0].freq, mhz(162) + 40_000);
        raw[40] ^= 1;
        assert!(!ok(&raw));
        assert!(!unpack(&raw).spots[i].used);
    }

    #[test]
    fn auto_uses_a_location_only_inside_its_radius() {
        load(Book::EMPTY);
        let (lat, lon) = places::pack_center(1).unwrap();
        assert_eq!(auto_pack(lat, lon), 1);
        // Far out in the Pacific: no radius contains the fix.
        assert_eq!(auto_pack(0, -1_400_000_000), 0);
        let mut b = Book::EMPTY;
        b.spots[0].used = true;
        b.spots[0].set_name(b"Bench");
        b.spots[0].lat = 100_000_000;
        b.spots[0].lon = 100_000_000;
        b.spots[0].radius_m = 5_000;
        load(b);
        assert_eq!(auto_pack(100_000_000, 100_000_000), USER0);
        load(Book::EMPTY);
    }
}
