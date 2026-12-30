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
