#![cfg_attr(target_os = "none", no_std, no_main)]

#[cfg(target_os = "none")]
use cortex_m::{Peripherals, delay::Delay};
#[cfg(target_os = "none")]
use stm32_metapac::{GPIOA, RCC, gpio::vals::Moder};

#[cfg(any(target_os = "none", test))]
fn blink_cycle(mut phase: impl FnMut(bool, u32)) {
    const HALF_PERIOD_MS: u32 = 500;
    phase(true, HALF_PERIOD_MS);
    phase(false, HALF_PERIOD_MS);
}

#[cfg(target_os = "none")]
#[cortex_m_rt::entry]
fn main() -> ! {
    const LD2_PIN: usize = 5;
    const HSI_HZ: u32 = 16_000_000;

    // SysTick uses the internal oscillator selected at reset.
    let mut delay = Delay::new(Peripherals::take().unwrap().SYST, HSI_HZ);

    RCC.ahb1enr().modify(|r| r.set_gpioaen(true));
    // Read back the clock enable before accessing GPIOA.
    let _ = RCC.ahb1enr().read();
    GPIOA
        .moder()
        .modify(|r| r.set_moder(LD2_PIN, Moder::OUTPUT));

    loop {
        blink_cycle(|on, duration_ms| {
            GPIOA.bsrr().write(|r| {
                r.set_bs(LD2_PIN, on);
                r.set_br(LD2_PIN, !on);
            });
            delay.delay_ms(duration_ms);
        });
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
    use super::blink_cycle;

    #[test]
    fn blink_cycle_holds_each_led_level_for_half_a_second() {
        let mut phases = Vec::new();
        blink_cycle(|on, duration_ms| phases.push((on, duration_ms)));

        assert_eq!(phases, [(true, 500), (false, 500)]);
    }
}
