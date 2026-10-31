//! 仅smoke：有界启动核验观察回执，不改变恢复调度／文件校验。
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metrics {
    count: u32,
    samples: Vec<Sample>,
    operations: Vec<Operation>,
    frames_ms: Vec<f64>,
    visible: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sample {
    at_ms: f64,
    running: bool,
    checked: u32,
    verified: u32,
    missing: u32,
    failed: u32,
    skipped: u32,
    incomplete: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Operation {
    name: String,
    elapsed_ms: f64,
    during_recovery: bool,
}

fn time(value: f64) -> bool {
    value.is_finite() && (0.0..=360_000.0).contains(&value)
}

impl Metrics {
    pub fn valid(&self, passed: bool) -> bool {
        matches!(self.count, 100 | 1000)
            && !self.samples.is_empty()
            && self.samples.len() <= 360
            && self.samples.iter().all(|sample| {
                time(sample.at_ms)
                    && sample.checked <= self.count
                    && sample.verified <= sample.checked
                    && sample.missing <= sample.checked
                    && sample.failed <= sample.checked
                    && sample.skipped <= self.count
                    && sample.verified + sample.missing + sample.failed == sample.checked
            })
            && self
                .samples
                .windows(2)
                .all(|pair| pair[1].at_ms > pair[0].at_ms && pair[1].checked >= pair[0].checked)
            && self.operations.len() <= 256
            && self.operations.iter().all(|operation| {
                matches!(
                    operation.name.as_str(),
                    "page" | "verify" | "review" | "cancel-review" | "ui-review" | "ui-cancel"
                ) && time(operation.elapsed_ms)
            })
            && self.frames_ms.len() <= 4000
            && self.frames_ms.iter().all(|value| time(*value))
            && self.frames_ms.windows(2).all(|pair| pair[1] > pair[0])
            && (!passed || {
                let first = &self.samples[0];
                let last = self.samples.last().expect("非空观察");
                self.visible
                    && first.running
                    && !last.running
                    && !last.incomplete
                    && last.missing == 0
                    && last.failed == 0
                    && last.skipped == 0
                    && last.verified == self.count - 1
                    && self.frames_ms.len() >= 30
                    && [
                        "page",
                        "verify",
                        "review",
                        "cancel-review",
                        "ui-review",
                        "ui-cancel",
                    ]
                    .iter()
                    .all(|name| {
                        self.operations
                            .iter()
                            .any(|operation| operation.name == *name && operation.during_recovery)
                    })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> serde_json::Value {
        serde_json::json!({"count":100,"visible":true,"samples":[
            {"atMs":1,"running":true,"checked":0,"verified":0,"missing":0,"failed":0,"skipped":0,"incomplete":false},
            {"atMs":25000,"running":false,"checked":99,"verified":99,"missing":0,"failed":0,"skipped":0,"incomplete":false}],
            "operations":(["page","verify","review","cancel-review","ui-review","ui-cancel"].map(|name|serde_json::json!({"name":name,"elapsedMs":2,"duringRecovery":true}))),
            "framesMs":((0..30).map(|i|i*100).collect::<Vec<_>>())})
    }
    fn valid(value: serde_json::Value) -> bool {
        serde_json::from_value::<Metrics>(value).is_ok_and(|value| value.valid(true))
    }
    #[test]
    fn rejects_missing_terminal_progress_bad_counters_and_nonconcurrent_actions() {
        assert!(valid(fixture()));
        for (field, value) in [
            ("running", serde_json::json!(true)),
            ("verified", serde_json::json!(98)),
            ("incomplete", serde_json::json!(true)),
        ] {
            let mut data = fixture();
            data["samples"][1][field] = value;
            assert!(!valid(data));
        }
        let mut data = fixture();
        data["operations"][0]["duringRecovery"] = false.into();
        assert!(!valid(data));
        let mut data = fixture();
        data["framesMs"] = serde_json::json!([0, 0]);
        assert!(!valid(data));
        let mut data = fixture();
        data["samples"][1]["atMs"] = 0.into();
        assert!(!valid(data));
        let mut data = fixture();
        data["count"] = 1001.into();
        assert!(!valid(data));
    }
}
