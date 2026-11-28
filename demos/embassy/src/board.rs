use embassy_stm32::gpio::{Level, Output, Speed};

use crate::blink::blink_once;

pub async fn blink_led() -> ! {
    let peripherals = embassy_stm32::init(Default::default());
    let mut led = Output::new(peripherals.PA5, Level::Low, Speed::Low);

    loop {
        blink_once(|| led.toggle()).await;
    }
}
