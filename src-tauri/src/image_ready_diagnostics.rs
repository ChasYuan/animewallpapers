//! 仅测量构建的图片就绪计数；load就绪不证明完整解码或呈现。
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Stats {
    pub mode: String,
    decode_calls: u64,
    load_calls: u64,
    completed: u64,
    failed: u64,
    cancelled: u64,
    active: u64,
}
impl Stats {
    fn counts(&self) -> [u64; 6] {
        [
            self.decode_calls,
            self.load_calls,
            self.completed,
            self.failed,
            self.cancelled,
            self.active,
        ]
    }
    fn valid(&self) -> bool {
        matches!(self.mode.as_str(), "decode" | "load")
            && self.counts().iter().all(|value| *value <= 1_000_000)
            && self.active <= 4
            && self.decode_calls + self.load_calls
                == self.completed + self.failed + self.cancelled + self.active
    }
}
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Report {
    baseline: Stats,
    current: Stats,
}
impl Report {
    pub fn valid(&self, passed: bool) -> bool {
        let (base, now) = (&self.baseline, &self.current);
        base.valid()
            && now.valid()
            && base.mode == now.mode
            && base.active == 0
            && base.counts()[..5]
                .iter()
                .zip(&now.counts()[..5])
                .all(|(a, b)| b >= a)
            && (if now.mode == "decode" {
                now.load_calls == base.load_calls
            } else {
                now.decode_calls == base.decode_calls
            })
            && (!passed
                || now.active == 0 && now.completed > base.completed && now.failed == base.failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Report {
        let baseline = Stats {
            mode: "load".into(),
            decode_calls: 4,
            load_calls: 0,
            completed: 4,
            failed: 0,
            cancelled: 0,
            active: 0,
        };
        let current = Stats {
            load_calls: 10,
            completed: 13,
            cancelled: 1,
            ..baseline.clone()
        };
        Report { baseline, current }
    }
    #[test]
    fn rejects_wrong_method_unknown_counts_and_false_idle_or_success() {
        let r = report();
        assert!(r.valid(true));
        let mut r = report();
        r.current.decode_calls += 1;
        r.current.completed += 1;
        assert!(!r.valid(true));
        let mut r = report();
        r.current.active = 1;
        r.current.completed -= 1;
        assert!(!r.valid(true));
        assert!(r.valid(false));
        let mut r = report();
        r.current.failed = 1;
        r.current.completed -= 1;
        assert!(!r.valid(true));
        assert!(r.valid(false));
        let mut r = report();
        r.current.cancelled = 2;
        assert!(!r.valid(false));
        let mut r = report();
        r.current.load_calls = u64::MAX;
        assert!(!r.valid(false));
    }
    #[test]
    fn baseline_is_bound_to_mode_and_monotonic_counts_without_unknown_fields() {
        let mut r = report();
        r.baseline.mode = "decode".into();
        assert!(!r.valid(false));
        let mut r = report();
        r.current.failed = 0;
        r.baseline.failed = 1;
        r.baseline.completed -= 1;
        assert!(!r.valid(false));
        let mut json = serde_json::to_value(report()).unwrap();
        json["current"]["imageUrl"] = "private".into();
        assert!(serde_json::from_value::<Report>(json).is_err());
    }
}
