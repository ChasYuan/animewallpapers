//! 仅smoke的图片CSS可见性观察；不将计算样式当作最终屏幕呈现。
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Report {
    protocol: String,
    mode: String,
    checks: u32,
    images: u32,
    mismatches: u32,
}

pub(crate) fn valid(report: &Report) -> bool {
    report.protocol == "ANIMEWALLPAPER_IMAGE_VISIBILITY_V1"
        && matches!(report.mode.as_str(), "visible" | "hidden")
        && (1..=60).contains(&report.checks)
        && (report.checks..=256 * report.checks).contains(&report.images)
        && report.mismatches == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_invalid_and_mismatched_visibility_observations() {
        let make = || {
            serde_json::json!({"protocol":"ANIMEWALLPAPER_IMAGE_VISIBILITY_V1",
            "mode":"hidden", "checks":2, "images":48, "mismatches":0})
        };
        assert!(valid(&serde_json::from_value(make()).unwrap()));
        for (key, value) in [
            ("protocol", serde_json::json!("old")),
            ("mode", serde_json::json!("collapse")),
            ("checks", serde_json::json!(0)),
            ("checks", serde_json::json!(61)),
            ("images", serde_json::json!(0)),
            ("images", serde_json::json!(513)),
            ("mismatches", serde_json::json!(1)),
        ] {
            let mut report = make();
            report[key] = value;
            assert!(!valid(&serde_json::from_value(report).unwrap()));
        }
        for key in ["checks", "images", "mismatches"] {
            let mut report = make();
            report[key] = serde_json::json!(true);
            assert!(serde_json::from_value::<Report>(report).is_err());
        }
        let mut report = make();
        report["privateUrl"] = serde_json::json!("rejected");
        assert!(serde_json::from_value::<Report>(report).is_err());
    }
}
