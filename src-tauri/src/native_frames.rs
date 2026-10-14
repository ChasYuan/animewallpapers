//! 显式测量构建读取GDK历史及分段after-paint轨迹；不驱动帧时钟或修改显示设置。
use crate::core::AppError;
#[cfg(target_os = "linux")]
use std::collections::BTreeMap;
use std::sync::Arc;
#[cfg(target_os = "linux")]
use std::sync::Mutex;

const TRACE_LIMIT: usize = 8192;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeFrame {
    pub counter: i64,
    pub complete: bool,
    pub frame_time_us: i64,
    pub presentation_time_us: Option<u64>,
    pub refresh_interval_us: Option<u64>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeFrameSnapshot {
    pub current_counter: i64,
    pub history_start: i64,
    pub frames: Vec<NativeFrame>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeFrameTrace {
    pub start_counter: i64,
    pub end_counter: i64,
    pub truncated: bool,
    pub frames: Vec<NativeFrame>,
}

#[derive(Default)]
#[cfg(target_os = "linux")]
pub struct NativeTraceState(Mutex<Collector>);

#[derive(Default)]
#[cfg(not(target_os = "linux"))]
pub struct NativeTraceState {
    _private: (),
}

#[derive(Default)]
#[cfg(target_os = "linux")]
struct Collector {
    attached: bool,
    active: bool,
    start_counter: i64,
    truncated: bool,
    started: Option<std::time::Instant>,
    frames: BTreeMap<i64, NativeFrame>,
}

#[cfg(target_os = "linux")]
impl Collector {
    fn record(&mut self, frame: NativeFrame) {
        if !self.active || frame.counter < self.start_counter {
            return;
        }
        let has_capacity = self.frames.len() < TRACE_LIMIT;
        match self.frames.entry(frame.counter) {
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                if !entry.get().complete || frame.complete {
                    entry.insert(frame);
                }
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                if has_capacity {
                    entry.insert(frame);
                } else {
                    self.truncated = true;
                }
            }
        }
    }
}

pub fn valid_trace(value: &NativeFrameTrace) -> bool {
    value.start_counter >= 0
        && value.end_counter >= value.start_counter.saturating_sub(1)
        && value.frames.len() <= TRACE_LIMIT
        && value.frames.iter().enumerate().all(|(index, frame)| {
            valid_frame(frame)
                && frame.counter >= value.start_counter
                && frame.counter <= value.end_counter
                && (index == 0 || value.frames[index - 1].counter < frame.counter)
        })
}

fn valid_frame(frame: &NativeFrame) -> bool {
    frame.frame_time_us >= 0
        && frame
            .presentation_time_us
            .is_none_or(|time| time > 0 && time <= i64::MAX as u64)
        && frame
            .refresh_interval_us
            .is_none_or(|time| time > 0 && time <= i64::MAX as u64)
}

#[cfg(target_os = "linux")]
fn collect_clock(collector: &mut Collector, clock: &gtk::gdk::FrameClock) {
    if !collector.active {
        return;
    }
    if collector
        .started
        .is_none_or(|started| started.elapsed().as_secs() >= 120)
    {
        collector.truncated = true;
        collector.active = false;
        return;
    }
    // 每次仅回读最近32帧，以补齐延后到达的呈现回执；不请求新帧。
    let current = clock.frame_counter();
    let start = collector
        .start_counter
        .max(clock.history_start())
        .max(current.saturating_sub(31));
    for counter in start..=current {
        if let Some(timing) = clock.timings(counter) {
            collector.record(NativeFrame {
                counter: timing.frame_counter(),
                complete: timing.is_complete(),
                frame_time_us: timing.frame_time(),
                presentation_time_us: timing.presentation_time().map(|time| time.get()),
                refresh_interval_us: timing.refresh_interval().map(|time| time.get()),
            });
        }
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TraceOperation {
    Begin,
    Finish,
}

#[tauri::command]
pub async fn measurement_native_frame_trace(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, Arc<NativeTraceState>>,
    operation: TraceOperation,
) -> Result<Option<NativeFrameTrace>, AppError> {
    check_scope(&window)?;
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        let state = state.inner().clone();
        let (sender, receiver) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |native| {
                if sender.is_closed() {
                    return;
                }
                let result = (|| {
                    let clock = native
                        .inner()
                        .frame_clock()
                        .ok_or_else(|| AppError::new("unsupported", "本窗口没有GDK帧时钟"))?;
                    let mut collector = state
                        .0
                        .lock()
                        .map_err(|_| AppError::new("internal", "原生帧采集状态不可用"))?;
                    match operation {
                        TraceOperation::Begin => {
                            if collector.started.is_some() {
                                return Err(AppError::new("busy", "上一段原生帧采集未结束"));
                            }
                            if !collector.attached {
                                let observer = state.clone();
                                clock.connect_after_paint(move |clock| {
                                    if let Ok(mut collector) = observer.0.lock() {
                                        collect_clock(&mut collector, clock);
                                    }
                                });
                                collector.attached = true;
                            }
                            collector.start_counter =
                                clock.frame_counter().saturating_add(1).max(0);
                            collector.frames.clear();
                            collector.truncated = false;
                            collector.started = Some(std::time::Instant::now());
                            collector.active = true;
                            Ok(None)
                        }
                        TraceOperation::Finish => {
                            if collector.started.is_none() {
                                return Err(AppError::new("invalid_input", "没有活动的原生帧采集"));
                            }
                            collect_clock(&mut collector, &clock);
                            collector.active = false;
                            collector.started = None;
                            let trace = NativeFrameTrace {
                                start_counter: collector.start_counter,
                                end_counter: clock.frame_counter(),
                                truncated: collector.truncated,
                                frames: std::mem::take(&mut collector.frames)
                                    .into_values()
                                    .collect(),
                            };
                            if valid_trace(&trace) {
                                Ok(Some(trace))
                            } else {
                                Err(AppError::new("unsupported", "原生帧轨迹无效"))
                            }
                        }
                    }
                })();
                if sender.send(result).is_err() && matches!(operation, TraceOperation::Begin) {
                    // 开始回执丢弃后不保留无人消费的采集段。
                    if let Ok(mut collector) = state.0.lock() {
                        collector.active = false;
                        collector.started = None;
                        collector.frames.clear();
                    }
                }
            })
            .map_err(|_| AppError::new("unsupported", "无法访问本窗口帧时钟"))?;
        tokio::time::timeout(std::time::Duration::from_secs(5), receiver)
            .await
            .map_err(|_| AppError::new("timeout", "原生帧采集调度超时"))?
            .map_err(|_| AppError::new("cancelled", "原生帧采集已取消"))?
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (state, operation);
        Err(AppError::new("unsupported", "GDK帧采集仅支持Linux测试构建"))
    }
}

fn check_scope(window: &tauri::WebviewWindow) -> Result<(), AppError> {
    if window.label() != "main"
        || std::env::var("ANIMEWALLPAPER_STABILITY_NATIVE_FRAMES").as_deref() != Ok("1")
        || !matches!(
            std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
            Ok("performance-stability"
                | "performance-stability-live"
                | "performance-stability-live-grid")
        )
    {
        Err(AppError::new("invalid_input", "仅供显式本窗口原生帧诊断"))
    } else {
        Ok(())
    }
}

pub fn valid_snapshot(value: &NativeFrameSnapshot) -> bool {
    value.current_counter >= -1
        && value.history_start >= 0
        && value.history_start <= value.current_counter.saturating_add(1)
        && value.frames.len() <= 256
        && value.frames.iter().enumerate().all(|(index, frame)| {
            frame.counter >= value.history_start
                && frame.counter <= value.current_counter
                && valid_frame(frame)
                && (index == 0 || value.frames[index - 1].counter < frame.counter)
        })
}

#[tauri::command]
pub async fn read_native_frame_history(
    window: tauri::WebviewWindow,
) -> Result<NativeFrameSnapshot, AppError> {
    check_scope(&window)?;
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        let (sender, receiver) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |native| {
                let result = native
                    .inner()
                    .frame_clock()
                    .ok_or_else(|| AppError::new("unsupported", "本窗口没有GDK帧时钟"))
                    .and_then(|clock| {
                        let current_counter = clock.frame_counter();
                        let history_start = clock.history_start().max(0);
                        let start = history_start.max(current_counter.saturating_sub(255));
                        let frames = (start..=current_counter)
                            .filter_map(|counter| clock.timings(counter))
                            .map(|timing| NativeFrame {
                                counter: timing.frame_counter(),
                                complete: timing.is_complete(),
                                frame_time_us: timing.frame_time(),
                                presentation_time_us: timing
                                    .presentation_time()
                                    .map(|time| time.get()),
                                refresh_interval_us: timing
                                    .refresh_interval()
                                    .map(|time| time.get()),
                            })
                            .collect();
                        let snapshot = NativeFrameSnapshot {
                            current_counter,
                            history_start,
                            frames,
                        };
                        if valid_snapshot(&snapshot) {
                            Ok(snapshot)
                        } else {
                            Err(AppError::new("unsupported", "原生帧时钟数据无效"))
                        }
                    });
                let _ = sender.send(result);
            })
            .map_err(|_| AppError::new("unsupported", "无法访问本窗口帧时钟"))?;
        receiver
            .await
            .map_err(|_| AppError::new("cancelled", "原生帧读取已取消"))?
    }
    #[cfg(not(target_os = "linux"))]
    Err(AppError::new("unsupported", "GDK帧诊断仅支持Linux测试构建"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(counter: i64, complete: bool) -> NativeFrame {
        NativeFrame {
            counter,
            complete,
            frame_time_us: counter * 100,
            presentation_time_us: complete.then_some(counter as u64 * 100 + 20),
            refresh_interval_us: Some(100),
        }
    }

    #[test]
    fn native_trace_rejects_reordered_out_of_scope_or_invalid_timing() {
        let mut trace = NativeFrameTrace {
            start_counter: 1,
            end_counter: 3,
            truncated: false,
            frames: vec![frame(1, true), frame(3, false)],
        };
        assert!(valid_trace(&trace)); // 缺帧保留给统计，不补造呈现记录。
        trace.frames.push(frame(2, true));
        assert!(!valid_trace(&trace));
        trace.frames.pop();
        trace.start_counter = 2;
        assert!(!valid_trace(&trace));
        trace.frames.clear();
        trace.end_counter = 1;
        assert!(valid_trace(&trace)); // 空段不假称有呈现。
        trace.end_counter = 0;
        assert!(!valid_trace(&trace));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn native_collector_updates_pending_timings_deduplicates_and_bounds_records() {
        let mut collector = Collector {
            active: true,
            start_counter: 1,
            ..Default::default()
        };
        collector.record(frame(0, true));
        assert!(collector.frames.is_empty());
        collector.record(frame(1, false));
        collector.record(frame(1, true));
        collector.record(frame(1, false));
        assert_eq!(collector.frames.len(), 1);
        assert!(collector.frames[&1].complete);
        for counter in 2..=TRACE_LIMIT as i64 + 1 {
            collector.record(frame(counter, false));
        }
        assert_eq!(collector.frames.len(), TRACE_LIMIT);
        assert!(collector.truncated);
        collector.record(frame(1, true));
        assert_eq!(collector.frames.len(), TRACE_LIMIT);
        collector.active = false;
        collector.record(frame(2, true));
        assert!(!collector.frames[&2].complete);
    }
    #[test]
    fn native_history_is_bounded_ordered_and_missing_presentation_stays_unknown() {
        let mut value = NativeFrameSnapshot {
            current_counter: 7,
            history_start: 0,
            frames: vec![NativeFrame {
                counter: 7,
                complete: true,
                frame_time_us: 100,
                presentation_time_us: None,
                refresh_interval_us: None,
            }],
        };
        assert!(valid_snapshot(&value));
        value.frames[0].presentation_time_us = Some(0);
        assert!(!valid_snapshot(&value));
        value.frames[0].presentation_time_us = Some(120);
        assert!(valid_snapshot(&value));
        value.frames[0].counter = 8;
        assert!(!valid_snapshot(&value));
        value.frames.clear();
        value.current_counter = -1;
        assert!(valid_snapshot(&value));
    }
}
