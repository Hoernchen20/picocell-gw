//! Provisioning button SW1 on GP22 (sketch.md section 2.4): active low, with a 10 kΩ
//! pull-up and 100 nF on the board.
//!
//! - Held while the gateway starts (power-up or the reset button): provisioning mode
//!   with the stored config kept. The gateway stays offline with the console on USB
//!   and the LED at 2 Hz; `commit` or `reboot` (button released) goes back online.
//! - Held for `HOLD` while online: restarts into that mode, as if held at the start.
//!
//! The button never unlocks the console: with a console password `login` is still
//! needed, and `erase` stays the way out of a forgotten one.

use core::sync::atomic::{AtomicBool, Ordering};

use embassy_futures::select::{Either, select};
use embassy_rp::gpio::Input;
use embassy_time::{Duration, Timer};
use log::warn;

use crate::boot;

/// How long the button must be held while online.
const HOLD: Duration = Duration::from_secs(3);
/// Samples at the start, all of them low for "held"; covers contact bounce.
const SAMPLES: u32 = 5;
const SAMPLE_GAP: Duration = Duration::from_millis(10);

/// Provisioning mode was asked for by the button on this start.
static FORCED: AtomicBool = AtomicBool::new(false);

/// Called once at the start: whether the button is held, or a long press restarted the
/// gateway. Logs the reason.
pub async fn check_at_start(pin: &Input<'static>) -> bool {
    // The pull-up needs a moment against the 100 nF (1 ms).
    Timer::after(SAMPLE_GAP).await;
    let mut held = true;
    for _ in 0..SAMPLES {
        held &= pin.is_low();
        Timer::after(SAMPLE_GAP).await;
    }
    let forced = held || boot::provisioning_restart();
    if held {
        warn!("provisioning button held at start: provisioning mode, stored config kept, offline");
    } else if forced {
        warn!("restarted by the provisioning button: provisioning mode, stored config kept, offline");
    }
    FORCED.store(forced, Ordering::Relaxed);
    forced
}

/// Provisioning mode was asked for by the button (the stored config may be complete).
pub fn forced() -> bool {
    FORCED.load(Ordering::Relaxed)
}

/// Online only: a press of `HOLD` restarts into provisioning mode; shorter ones do
/// nothing.
#[embassy_executor::task]
pub async fn button_task(mut pin: Input<'static>) -> ! {
    loop {
        pin.wait_for_low().await;
        if let Either::Second(()) = select(pin.wait_for_high(), Timer::after(HOLD)).await {
            warn!("provisioning button held for {} s: restarting into provisioning mode", HOLD.as_secs());
            // Time for the log line to reach the console.
            Timer::after_millis(200).await;
            boot::restart_provisioning();
        }
    }
}
