#![cfg_attr(target_os = "none", no_std, no_main)]

#[cfg(target_os = "none")]
use embassy_executor::Spawner;
#[cfg(target_os = "none")]
use embassy_stm32::gpio::{Level, Output, Speed};

#[cfg(any(target_os = "none", test))]
async fn blink_once(toggle: impl FnOnce()) {
    embassy_time::Timer::after_millis(500).await;
    toggle();
}

#[cfg(target_os = "none")]
#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let peripherals = embassy_stm32::init(Default::default());
    let mut led = Output::new(peripherals.PA5, Level::Low, Speed::Low);

    loop {
        blink_once(|| led.toggle()).await;
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        cortex_m::asm::wfi();
    }
}

#[cfg(all(test, not(target_os = "none")))]
mod tests {
    use std::{
        cell::Cell,
        future::Future,
        pin::pin,
        task::{Context, Waker},
    };

    use embassy_time::{Duration, MockDriver};

    use super::blink_once;

    #[test]
    fn toggles_the_led_once_at_the_deadline() {
        let clock = MockDriver::get();
        clock.reset();

        let toggles = Cell::new(0);
        let mut blink = pin!(blink_once(|| toggles.set(toggles.get() + 1)));
        let mut context = Context::from_waker(Waker::noop());
        assert!(blink.as_mut().poll(&mut context).is_pending());

        clock.advance(Duration::from_millis(499));
        assert!(blink.as_mut().poll(&mut context).is_pending());
        assert_eq!(toggles.get(), 0);

        clock.advance(Duration::from_millis(1));
        assert!(blink.as_mut().poll(&mut context).is_ready());
        assert_eq!(toggles.get(), 1);
    }
}
