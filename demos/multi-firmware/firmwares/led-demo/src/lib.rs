#![no_std]

#[cfg(target_os = "none")]
pub use common::value;

#[cfg(not(target_os = "none"))]
pub fn value() -> u8 {
    simulator::read_value([42].as_slice()).expect("the demo input contains a byte")
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
