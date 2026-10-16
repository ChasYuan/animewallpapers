//! 仅测量构建：不初始化网络、窗口或业务目录，检查编译进来的前端桥。
use serde::Serialize;

pub const ARGUMENT: &str = "--animewallpaper-measurement-preflight-v1";
const PROTOCOL: &str = "ANIMEWALLPAPER_MEASUREMENT_PREFLIGHT_V1";
const MAX_ASSETS: usize = 128;
const MAX_JAVASCRIPT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Frontend {
    bridge: bool,
    dom_cohort: bool,
    image_ready: bool,
}

fn inspect<'a>(scripts: impl Iterator<Item = &'a [u8]>) -> Result<Frontend, &'static str> {
    let mut result = Frontend::default();
    let mut bytes = 0usize;
    for script in scripts {
        bytes = bytes.checked_add(script.len()).ok_or("asset_budget")?;
        if bytes > MAX_JAVASCRIPT_BYTES {
            return Err("asset_budget");
        }
        let text = std::str::from_utf8(script).map_err(|_| "asset_encoding")?;
        // 三个入口必须同属桥模块；普通前端不会生成这个模块。
        if text.contains("__ANIMEWALLPAPER_PREVIEW_QUEUE__")
            && text.contains("__ANIMEWALLPAPER_MEASUREMENT_BRIDGE_V1__")
        {
            result.bridge = true;
            result.dom_cohort |= text.contains("__ANIMEWALLPAPER_DOM_COHORT__");
            result.image_ready |= text.contains("__ANIMEWALLPAPER_SET_IMAGE_READY_MODE__");
        }
    }
    Ok(result)
}

pub fn report(context: &tauri::Context<tauri::Wry>) -> String {
    let assets = context.assets();
    let mut scripts = Vec::new();
    let result = (|| {
        // iter 返回压缩正文，get 才解压。资源是本次编译的可信常量；
        // get 内部会分配单份解压缓冲，返回后再限制累计可接受大小。
        for (index, (key, _)) in assets.iter().enumerate() {
            if index >= MAX_ASSETS {
                return Err("asset_count");
            }
            if key.ends_with(".js") {
                let script = assets.get(&key.as_ref().into()).ok_or("asset_read")?;
                let size: usize = scripts
                    .iter()
                    .map(|value: &std::borrow::Cow<'_, [u8]>| value.len())
                    .sum();
                if script.len() > MAX_JAVASCRIPT_BYTES.saturating_sub(size) {
                    return Err("asset_budget");
                }
                scripts.push(script);
            }
        }
        inspect(scripts.iter().map(|value| value.as_ref()))
    })();
    let (frontend, error) = match result {
        Ok(frontend) => (frontend, None),
        Err(error) => (Frontend::default(), Some(error)),
    };
    serde_json::json!({"protocol": PROTOCOL, "frontend": frontend, "error": error}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_split_or_invalid_bridge_is_not_accepted() {
        assert!(
            !inspect([b"ordinary".as_slice()].into_iter())
                .unwrap()
                .bridge
        );
        assert!(
            !inspect(
                [
                    b"__ANIMEWALLPAPER_MEASUREMENT_BRIDGE_V1__".as_slice(),
                    b"__ANIMEWALLPAPER_PREVIEW_QUEUE__".as_slice(),
                ]
                .into_iter()
            )
            .unwrap()
            .bridge
        );
        assert!(inspect([b"\xff".as_slice()].into_iter()).is_err());
        assert!(inspect([vec![b' '; MAX_JAVASCRIPT_BYTES + 1].as_slice()].into_iter()).is_err());
    }

    #[test]
    fn bridge_reports_only_available_capabilities() {
        let script = b"__ANIMEWALLPAPER_MEASUREMENT_BRIDGE_V1__ __ANIMEWALLPAPER_PREVIEW_QUEUE__ __ANIMEWALLPAPER_DOM_COHORT__";
        let result = inspect([script.as_slice()].into_iter()).unwrap();
        assert!(result.bridge && result.dom_cohort && !result.image_ready);
    }
}
