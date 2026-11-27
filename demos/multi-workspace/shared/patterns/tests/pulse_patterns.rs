use std::time::Duration;

use patterns::{FAST, PulsePattern, SLOW};

#[test]
fn published_patterns_have_the_expected_cycle_lengths() {
    let cycle_length = |pattern: PulsePattern| {
        Duration::from_millis(u64::from(pattern.on.0))
            + Duration::from_millis(u64::from(pattern.off.0))
    };

    assert_eq!(cycle_length(FAST), Duration::from_millis(200));
    assert_eq!(cycle_length(SLOW), Duration::from_secs(1));
}
