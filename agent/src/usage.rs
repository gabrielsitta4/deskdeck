use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Weekly {
    pub percent: u8,
    pub resets_at: String,
}

#[derive(Deserialize)]
struct UsageFile {
    seven_day: Option<Window>,
}

#[derive(Deserialize)]
struct Window {
    utilization: f64,
    resets_at: String,
}

pub fn weekly(cache_file: &Path) -> Option<Weekly> {
    parse(&std::fs::read_to_string(cache_file).ok()?)
}

fn parse(text: &str) -> Option<Weekly> {
    let window = serde_json::from_str::<UsageFile>(text).ok()?.seven_day?;
    Some(Weekly {
        percent: window.utilization.round().clamp(0.0, 100.0) as u8,
        resets_at: window.resets_at,
    })
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_the_weekly_window() {
        let weekly = parse(r#"{"five_hour":null,"seven_day":{"utilization":24.6,"resets_at":"2026-12-21T23:00:00+00:00"}}"#).unwrap();
        assert_eq!(weekly.percent, 25);
        assert_eq!(weekly.resets_at, "2026-12-21T23:00:00+00:00");
    }

    #[test]
    fn missing_window_is_none() {
        assert!(parse(r#"{"seven_day":null}"#).is_none());
    }
}
