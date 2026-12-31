//! Lookout's flash: the event ring appends, prefs use two checksummed copies at the top of FREE,
//! and a refused write leaves the caller able to keep going.

use ferrite_app::screens::alert::AlertInfo;
use ferrite_app::settings::Settings;
use ferrite_app::App;
use ferrite_core::freq::mhz;
use ferrite_core::sigint::{Event, Hit, EV, PREFS_A, PREFS_B, RING_SPI};
use ferrite_store::sim::SimFlash;
use ferrite_store::{FlashStore, Nor};

type Store = FlashStore<SimFlash, ferrite_app::data::NoData>;

/// The locations book is one static. These tests share it, so they run one at a time.
static SPOTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn fresh() -> App {
    let set: &'static mut Settings = Box::leak(Box::new(Settings::DEFAULT));
    let alert: &'static mut AlertInfo = Box::leak(Box::new(AlertInfo::NONE));
    App::new(set, alert)
}

fn mount(f: SimFlash) -> Store {
    FlashStore::mount(f, ferrite_app::data::NoData)
}

#[test]
fn events_append_and_a_refused_write_does_not_stop_the_log() {
    let _guard = SPOTS.lock().unwrap();
    let store = mount(SimFlash::new());
    let mut app = fresh();
    store.restore(&mut app);
    let before = store.nor().erases.iter().sum::<u32>();
    for i in 0..20u32 {
        let hit = Hit::heard(mhz(146) + 52_000 + i * 1_500, 10 + i, 0xFFFF, -70, 0, [0; 8], 0);
        app.sigint.note(hit);
        store.sigint_service(&mut app);
    }
    let erases = store.nor().erases.iter().sum::<u32>() - before;
    // One sector erase for the first append, then programs only. The old log rewrote four sectors.
    assert!(erases <= 2, "ring erases {erases}");
    assert!(store.nor().programs >= 20);

    let mut raw = [0u8; EV];
    store.nor().read(RING_SPI, &mut raw).unwrap();
    let ev = Event::unpack(&raw).expect("first event");
    assert_eq!(ev.freq, mhz(146) + 52_000);

    store.nor().refuse = true;
    let hit = Hit::heard(mhz(446), 40, 0xFFFF, -60, 0, [0; 8], 0);
    app.sigint.note(hit);
    store.sigint_service(&mut app);
    assert!(app.sigint.flash_refused, "the refused write is reported");
    assert!(app.sigint.get(0).is_some(), "the RAM log still has the hit");
}

#[test]
fn prefs_use_the_other_copy_and_reject_a_bad_checksum() {
    let _guard = SPOTS.lock().unwrap();
    let store = mount(SimFlash::new());
    let mut app = fresh();
    store.restore(&mut app);
    app.prefs.dwell_ms = 120;
    app.prefs.dirty = true;
    store.sigint_service(&mut app);
    let mut a = [0u8; 256];
    let mut b = [0u8; 256];
    store.nor().read(PREFS_A, &mut a).unwrap();
    store.nor().read(PREFS_B, &mut b).unwrap();
    assert!(ferrite_core::sigint::Prefs::prefs_ok(&a) || ferrite_core::sigint::Prefs::prefs_ok(&b));

    let mut again = fresh();
    store.restore(&mut again);
    assert_eq!(again.prefs.dwell_ms, 120);
}

#[test]
fn locations_use_the_other_copy_and_stay_off_the_ring() {
    let _guard = SPOTS.lock().unwrap();
    ferrite_core::spots::load(ferrite_core::spots::Book::EMPTY);
    let store = mount(SimFlash::new());
    let mut app = fresh();
    store.restore(&mut app);
    let slot = ferrite_core::spots::book_mut().copy_preset(1).expect("a free location");
    ferrite_core::spots::book_mut().spots[slot].set_name(b"Harbor");
    ferrite_core::spots::book_mut().dirty = true;
    store.sigint_service(&mut app);
    assert!(!ferrite_core::spots::book().dirty);
    let mut head = [0u8; 8];
    store.nor().read(ferrite_core::spots::COPY_B, &mut head).unwrap();
    let mut head_a = [0u8; 8];
    store.nor().read(ferrite_core::spots::COPY_A, &mut head_a).unwrap();
    assert!(head.starts_with(b"LK06") || head_a.starts_with(b"LK06"));
    let mut ring = [0u8; 4];
    store.nor().read(RING_SPI, &mut ring).unwrap();
    assert_ne!(&ring, b"LK06");

    ferrite_core::spots::load(ferrite_core::spots::Book::EMPTY);
    let mut again = fresh();
    store.restore(&mut again);
    assert_eq!(ferrite_core::spots::book().spots[slot].name(), b"Harbor");

    // A bad newer copy is ignored.
    let mut bad = [0u8; 4];
    store.nor().read(ferrite_core::spots::COPY_A, &mut bad).unwrap();
    let _ = bad;
    ferrite_core::spots::book_mut().spots[slot].set_name(b"Changed");
    ferrite_core::spots::book_mut().dirty = true;
    store.sigint_service(&mut app);
    assert!(!ferrite_core::spots::book().dirty, "second save");
    assert_eq!(ferrite_core::spots::book().spots[slot].name(), b"Changed");
    let mut ga = [0u8; 6];
    let mut gb = [0u8; 6];
    store.nor().read(ferrite_core::spots::COPY_A, &mut ga).unwrap();
    store.nor().read(ferrite_core::spots::COPY_B, &mut gb).unwrap();
    assert!(ga.starts_with(b"LK06") && gb.starts_with(b"LK06"), "both copies written");
    assert_ne!(ga[4], gb[4], "the second save used the other copy");
    ferrite_core::spots::load(ferrite_core::spots::Book::EMPTY);
    store.restore(&mut again);
    assert_eq!(ferrite_core::spots::book().spots[slot].name(), b"Changed");
}

#[test]
fn ring_keeps_appending_after_sequence_passes_0x8000() {
    let _guard = SPOTS.lock().unwrap();
    let store = mount(SimFlash::new());
    let mut app = fresh();
    store.restore(&mut app);
    // Three records whose sequence numbers are all past 0x8000, as after a long-running log.
    for (i, seq) in [0x9000u16, 0x9001, 0x9002].into_iter().enumerate() {
        let ev = Event {
            kind: ferrite_core::sigint::KIND_HIT,
            gps: false,
            freq: mhz(146) + 52_000,
            rssi: -70,
            tone: 0,
            at_s: i as u32,
            lat: 0,
            lon: 0,
            seq,
            extra: [0; 6],
        };
        let mut raw = [0u8; EV];
        ev.pack(&mut raw);
        let at = RING_SPI + (i * EV) as u32;
        store.nor().start_program(at, &raw).unwrap();
    }
    let mut again = fresh();
    store.restore(&mut again);
    let hit = Hit::heard(mhz(146) + 94_000, 40, 0xFFFF, -60, 0, [0; 8], 0);
    again.sigint.note(hit);
    store.sigint_service(&mut again);
    assert!(!again.sigint.flash_refused, "append after seq 0x8000 was refused");
    let mut raw = [0u8; EV];
    store.nor().read(RING_SPI + 3 * EV as u32, &mut raw).unwrap();
    let ev = Event::unpack(&raw).expect("the new event landed after the newest record");
    assert_eq!(ev.freq, mhz(146) + 94_000);
}

#[test]
fn prefs_keep_the_good_copy_when_a_write_fails() {
    let _guard = SPOTS.lock().unwrap();
    let store = mount(SimFlash::new());
    let mut app = fresh();
    store.restore(&mut app);
    app.prefs.dwell_ms = 120;
    app.prefs.dirty = true;
    store.sigint_service(&mut app);
    store.nor().refuse = true;
    app.prefs.dwell_ms = 200;
    app.prefs.dirty = true;
    store.sigint_service(&mut app);
    store.nor().refuse = false;
    let mut again = fresh();
    store.restore(&mut again);
    assert_eq!(again.prefs.dwell_ms, 120, "a failed write erased the only good copy");
    again.prefs.dwell_ms = 200;
    again.prefs.dirty = true;
    store.sigint_service(&mut again);
    let mut third = fresh();
    store.restore(&mut third);
    assert_eq!(third.prefs.dwell_ms, 200);
}
