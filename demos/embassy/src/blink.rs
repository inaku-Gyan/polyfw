pub async fn blink_once(toggle: impl FnOnce()) {
    embassy_time::Timer::after_millis(500).await;
    toggle();
}

#[cfg(test)]
mod tests {
    use core::{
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
