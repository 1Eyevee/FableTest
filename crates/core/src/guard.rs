//! The rule of the small second program that watches the first.

/// Seconds a run must last to count as healthy.
pub const HEALTHY: u64 = 60;
/// Quick crashes in a row after which Glass Desktop stays off and Windows starts normally.
pub const LIMIT: u32 = 3;

/// How many quick crashes in a row there are after a run that lasted `uptime` seconds.
pub fn strikes(before: u32, uptime: u64) -> u32 {
    if uptime >= HEALTHY {
        1
    } else {
        before + 1
    }
}
/// Start it again after it ended with `code`? Leaving on purpose ends with 0.
pub fn restart(code: u32, strikes: u32) -> bool {
    code != 0 && strikes < LIMIT
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn three_quick_crashes_and_it_stays_off() {
        assert!(!restart(0, 0), "quitting is not a crash");
        let (a, b, c) = (strikes(0, 5), strikes(1, 5), strikes(2, 5));
        assert_eq!(
            (restart(1, a), restart(1, b), restart(1, c)),
            (true, true, false)
        );
        assert!(
            restart(1, strikes(2, 3600)),
            "a crash after a long run starts the count again"
        );
    }
}
