pub fn clock(seconds: f64) -> String {
    let value = if seconds.is_finite() && seconds > 0.0 {
        seconds as u64
    } else {
        0
    };
    format!("{:02}:{:02}", value / 60, value % 60)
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
}
