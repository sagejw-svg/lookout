//! Lookout v8 tool state: spectrum bins, Geiger scale, trainer score.
//! Receive only. The radio keeps the arrays in a static so they are not built on the UI stack.

/// Spectrum bins. 60 bins at 4 px fill the 240 px plot.
pub const BINS: usize = 60;
/// Waterfall rows kept for the spectrum screen.
pub const WF_ROWS: usize = 16;

/// Steps the spectrum offers, in 10 Hz units. 25 kHz is the default.
pub const STEPS: [u32; 6] = [500, 625, 1_000, 1_250, 2_500, 5_000];

#[derive(Clone, Copy, Debug)]
pub struct State {
    pub live: [i16; BINS],
    pub peak: [i16; BINS],
    pub wf: [[u8; BINS]; WF_ROWS],
    pub wf_at: u8,
    pub bin: u8,
    pub mark: u8,
    pub step: u8,
    /// Control-strip field: 0 band, 1 step, 2 threshold, 3 squelch.
    pub focus: u8,
    pub peak_on: bool,
    pub wf_on: bool,
    pub centre: u32,
    /// True after the spectrum has finished one pass of its bins.
    pub swept: bool,
    pub geiger_lo: i16,
    pub geiger_hi: i16,
    pub geiger_at: u32,
    pub train_lesson: u8,
    pub train_score: u8,
    pub train_asked: u8,
    pub train_choice: [u8; 4],
}

impl State {
    pub const EMPTY: State = State {
        live: [-127; BINS],
        peak: [-127; BINS],
        wf: [[0; BINS]; WF_ROWS],
        wf_at: 0,
        bin: 0,
        mark: (BINS / 2) as u8,
        step: 4,
        focus: 1,
        peak_on: true,
        wf_on: true,
        centre: 0,
        swept: false,
        geiger_lo: -110,
        geiger_hi: -60,
        geiger_at: 0,
        train_lesson: 0,
        train_score: 0,
        train_asked: 0,
        train_choice: [0; 4],
    };

    pub fn step_hz10(&self) -> u32 {
        STEPS[self.step as usize % STEPS.len()]
    }

    /// Clicks per second from the level between the low and high marks. Silence still clicks once.
    pub fn geiger_rate(rssi: i16, lo: i16, hi: i16) -> u8 {
        let hi = hi.max(lo + 1);
        if rssi <= lo {
            return 1;
        }
        let span = (hi - lo) as i32;
        let pos = (rssi - lo) as i32;
        let rate = 1 + (pos * pos * 24) / (span * span);
        rate.clamp(1, 25) as u8
    }
}

impl Default for State {
    fn default() -> Self {
        State::EMPTY
    }
}

#[cfg(target_os = "none")]
static mut RADIO_V8: core::mem::MaybeUninit<State> = core::mem::MaybeUninit::uninit();
#[cfg(target_os = "none")]
static mut RADIO_V8_READY: bool = false;

#[cfg(target_os = "none")]
fn radio_v8() -> *mut State {
    unsafe {
        if !RADIO_V8_READY {
            (*core::ptr::addr_of_mut!(RADIO_V8)).write(State::EMPTY);
            RADIO_V8_READY = true;
        }
        (*core::ptr::addr_of_mut!(RADIO_V8)).as_mut_ptr()
    }
}

/// The v8 tool state the App holds. On the radio this is a handle to the static.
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
        unsafe {
            &*radio_v8()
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
        unsafe {
            &mut *radio_v8()
        }
        #[cfg(not(target_os = "none"))]
        {
            &mut self.state
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geiger_rate_rises_with_the_level() {
        assert_eq!(State::geiger_rate(-120, -110, -60), 1);
        assert!(State::geiger_rate(-70, -110, -60) > State::geiger_rate(-100, -110, -60));
        assert_eq!(State::geiger_rate(-40, -110, -60), 25);
    }
}
