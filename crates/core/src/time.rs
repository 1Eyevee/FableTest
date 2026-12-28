//! The date and clock on the menu bar.

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `Mon 28 Dec  11:05`. `weekday` counts from Sunday = 0, `month` from January = 1.
pub fn menu_clock(weekday: u32, day: u32, month: u32, hour: u32, minute: u32) -> String {
    let (d, m) = (
        DAYS[weekday as usize % 7],
        MONTHS[(month.max(1) as usize - 1) % 12],
    );
    format!("{d} {day} {m}  {hour}:{minute:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_clock_reads_like_a_menu_bar() {
        assert_eq!(super::menu_clock(1, 28, 12, 11, 5), "Mon 28 Dec  11:05");
        assert_eq!(super::menu_clock(0, 1, 1, 0, 0), "Sun 1 Jan  0:00");
    }
}
