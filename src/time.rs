pub fn clock(seconds: f64) -> String {
    let value = if seconds.is_finite() && seconds > 0.0 {
        seconds as u64
    } else {
        0
    };
    let hours = value / 3600;
    if hours > 0 {
        format!("{hours:02}:{:02}:{:02}", value / 60 % 60, value % 60)
    } else {
        format!("{:02}:{:02}", value / 60, value % 60)
    }
}

pub fn format_time(position: f64, duration: f64) -> String {
    let total = if duration.is_finite() && duration > 0.0 {
        clock(duration)
    } else {
        "--:--".to_string()
    };
    format!("{} / {}", clock(position), total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_time_handles_zero_and_missing() {
        assert_eq!(format_time(0.0, 130.0), "00:00 / 02:10");
        assert_eq!(format_time(83.0, 0.0), "01:23 / --:--");
    }

    #[test]
    fn format_time_clamps_negative_position() {
        assert_eq!(format_time(-5.0, 130.0), "00:00 / 02:10");
    }

    #[test]
    fn hours_appear_once_the_clock_reaches_one() {
        assert_eq!(clock(59.9), "00:59");
        assert_eq!(clock(3661.0), "01:01:01");
        assert_eq!(format_time(3661.0, 7200.0), "01:01:01 / 02:00:00");
    }
}
