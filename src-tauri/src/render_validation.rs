//! 显式测试构建保存本窗口的WebKit合成快照；不读取桌面或接受自由路径。
use crate::core::AppError;

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Capture {
    Grid,
    Viewer,
    Zoom,
    Returned,
    Hidden,
    Sample,
    Jpeg,
    Original,
    AccountWideLight,
    AccountWideDark,
    AccountNarrowLight,
    AccountNarrowDark,
    DownloadNarrowLight,
    DownloadNarrowDark,
}

impl Capture {
    #[cfg(target_os = "linux")]
    fn name(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Viewer => "viewer",
            Self::Zoom => "zoom",
            Self::Returned => "returned",
            Self::Hidden => "hidden",
            Self::Sample => "sample",
            Self::Jpeg => "jpeg",
            Self::Original => "original",
            Self::AccountWideLight => "account-wide-light",
            Self::AccountWideDark => "account-wide-dark",
            Self::AccountNarrowLight => "account-narrow-light",
            Self::AccountNarrowDark => "account-narrow-dark",
            Self::DownloadNarrowLight => "download-narrow-light",
            Self::DownloadNarrowDark => "download-narrow-dark",
        }
    }
}

fn capture_allowed(mode: &str, capture: Capture) -> bool {
    let download = matches!(
        capture,
        Capture::DownloadNarrowLight | Capture::DownloadNarrowDark
    );
    let account = matches!(
        capture,
        Capture::AccountWideLight
            | Capture::AccountWideDark
            | Capture::AccountNarrowLight
            | Capture::AccountNarrowDark
    );
    if mode == "navigation-history" || mode == "numbered-pages" {
        matches!(capture, Capture::Grid | Capture::Viewer | Capture::Returned)
    } else if mode == "download-list-states" {
        download
    } else if mode == "account-previews" {
        account
    } else {
        !account
            && !download
            && matches!(
                mode,
                "viewer-render" | "viewer-render-live" | "viewer-variant"
            )
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    capture: &'static str,
    width: u32,
    height: u32,
    bytes: u64,
    sha256: String,
    geometry: Geometry,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Geometry {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    viewport_width: f64,
    viewport_height: f64,
    clip_x: f64,
    clip_y: f64,
    clip_width: f64,
    clip_height: f64,
    dpr: f64,
}

impl Geometry {
    fn valid(&self) -> bool {
        [
            self.x,
            self.y,
            self.width,
            self.height,
            self.viewport_width,
            self.viewport_height,
            self.clip_x,
            self.clip_y,
            self.clip_width,
            self.clip_height,
            self.dpr,
        ]
        .iter()
        .all(|value| value.is_finite() && value.abs() <= 16384.0)
            && self.width > 0.0
            && self.height > 0.0
            && self.viewport_width > 0.0
            && self.viewport_width <= 4096.0
            && self.viewport_height > 0.0
            && self.viewport_height <= 4096.0
            && self.clip_width > 0.0
            && self.clip_height > 0.0
            && self.dpr >= 0.5
            && self.dpr <= 4.0
    }
}

fn failure() -> AppError {
    AppError::new(
        "render_validation",
        "本窗口合成快照未确认完成，已有证据保留",
    )
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reference {
    Preview,
    Sample,
    Jpeg,
    Original,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceReceipt {
    kind: &'static str,
    post_id: u64,
    width: u32,
    height: u32,
    bytes: u64,
    sha256: String,
}

#[tauri::command]
pub async fn save_render_reference(
    window: tauri::WebviewWindow,
    resources: tauri::State<'_, std::sync::Arc<crate::resources::Resources>>,
    resource: String,
    kind: Reference,
) -> Result<ReferenceReceipt, AppError> {
    if window.label() != "main"
        || !matches!(
            std::env::var("ANIMEWALLPAPER_SMOKE").as_deref(),
            Ok("viewer-render-live" | "viewer-variant")
        )
        || resource.len() > 160
    {
        return Err(failure());
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (resources, resource, kind);
        Err(failure())
    }
    #[cfg(target_os = "linux")]
    {
        use tauri::Manager;
        let _slot = SLOT.try_acquire().map_err(|_| failure())?;
        use crate::resources::ViewerVariant;
        let (kind_name, selected, bit) = match kind {
            Reference::Preview => ("preview", None, 1),
            Reference::Sample => ("sample", Some(ViewerVariant::Sample), 2),
            Reference::Jpeg => ("jpeg", Some(ViewerVariant::Jpeg), 4),
            Reference::Original => ("original", Some(ViewerVariant::Original), 8),
        };
        let post = resources.render_reference_kind(&resource, selected)?;
        if REFERENCES.fetch_or(bit, std::sync::atomic::Ordering::Relaxed) & bit != 0 {
            return Err(failure());
        }
        // 复读同一活动租约的受控正文；预览可命中缓存，Sample可能再次匿名读取。
        // 不声称此参考是首次响应字节，后续实际像素比较必须另外通过。
        let (body, mime) = tokio::time::timeout(
            std::time::Duration::from_secs(25),
            resources.read(&resource),
        )
        .await
        .map_err(|_| failure())??;
        let after = resources.render_reference_kind(&resource, selected)?;
        let format = match mime {
            "image/jpeg" => crate::core::image::FileFormat::Jpeg,
            "image/png" => crate::core::image::FileFormat::Png,
            _ => return Err(failure()),
        };
        let selected = selected.unwrap_or(ViewerVariant::Sample);
        let budget = crate::resources::viewer::budget(selected, format);
        if after.post_id != post.post_id || body.len() > budget.bytes {
            return Err(failure());
        }
        let root = window
            .path()
            .app_data_dir()
            .map_err(|_| failure())?
            .join("render-validation");
        let receipt = tauri::async_runtime::spawn_blocking(move || {
            use sha2::{Digest, Sha256};
            use std::io::Write;
            let (width, height) = image::ImageReader::with_format(
                std::io::Cursor::new(&body),
                format.decoder_format(),
            )
            .into_dimensions()
            .map_err(|_| failure())?;
            if !budget.allows(body.len() as u64, width, height) {
                return Err(failure());
            }
            crate::resources::viewer::validate_body(&body, format, (width, height), selected)?;
            let metadata = std::fs::symlink_metadata(&root).map_err(|_| failure())?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err(failure());
            }
            let kind = kind_name;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(root.join(if matches!(kind, "jpeg" | "original") {
                    format!("{kind}-source.{}", format.extension())
                } else {
                    format!("{kind}.{}", format.extension())
                }))
                .map_err(|_| failure())?;
            file.write_all(&body)
                .and_then(|_| file.sync_all())
                .map_err(|_| failure())?;
            Ok(ReferenceReceipt {
                kind,
                post_id: post.post_id,
                width,
                height,
                bytes: body.len() as u64,
                sha256: format!("{:x}", Sha256::digest(&body)),
            })
        })
        .await
        .map_err(|_| failure())??;
        eprintln!(
            "M2_RENDER_REFERENCE {}",
            serde_json::to_string(&receipt).map_err(|_| failure())?
        );
        Ok(receipt)
    }
}

#[cfg(target_os = "linux")]
static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
#[cfg(target_os = "linux")]
static ATTEMPTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(target_os = "linux")]
static REFERENCES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
#[cfg(any(target_os = "linux", test))]
const MAX_PIXELS: u64 = 16 * 1024 * 1024;

#[cfg(any(target_os = "linux", test))]
fn valid_size(width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && width <= 4096
        && height <= 4096
        && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

#[tauri::command]
pub async fn capture_render_validation(
    window: tauri::WebviewWindow,
    capture: Capture,
    geometry: Geometry,
) -> Result<Receipt, AppError> {
    if window.label() != "main"
        || !std::env::var("ANIMEWALLPAPER_SMOKE").is_ok_and(|mode| capture_allowed(&mode, capture))
        || !geometry.valid()
    {
        return Err(failure());
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (capture, geometry);
        Err(failure())
    }
    #[cfg(target_os = "linux")]
    {
        use gtk::{gio::prelude::CancellableExt, prelude::WidgetExt};
        use tauri::Manager;
        use webkit2gtk::WebViewExt;
        let slot = SLOT.try_acquire().map_err(|_| failure())?;
        ATTEMPTS
            .try_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |count| (count < 8).then_some(count + 1),
            )
            .map_err(|_| failure())?;
        let root = window
            .path()
            .app_data_dir()
            .map_err(|_| failure())?
            .join("render-validation");
        let cancel = gtk::gio::Cancellable::new();
        let native_cancel = cancel.clone();
        let (sender, receiver) = tokio::sync::oneshot::channel();
        window
            .with_webview(move |native| {
                if sender.is_closed() {
                    return;
                }
                let view = native.inner();
                if !valid_size(
                    view.allocated_width().max(0) as u32,
                    view.allocated_height().max(0) as u32,
                ) || !view.is_visible()
                    || !view.is_mapped()
                {
                    let _ = sender.send(Err(failure()));
                    return;
                }
                view.snapshot(
                    webkit2gtk::SnapshotRegion::Visible,
                    webkit2gtk::SnapshotOptions::NONE,
                    Some(&native_cancel),
                    move |result| {
                        // 持有唯一槽直到本机异步回调完成，即使IPC等待已超时。
                        let _slot = slot;
                        if sender.is_closed() {
                            return;
                        }
                        let pixels = result.map_err(|_| failure()).and_then(surface_rgb);
                        let _ = sender.send(pixels);
                    },
                );
            })
            .map_err(|_| failure())?;
        let pixels = match tokio::time::timeout(std::time::Duration::from_secs(10), receiver).await
        {
            Ok(result) => result.map_err(|_| failure())??,
            Err(_) => {
                cancel.cancel();
                return Err(failure());
            }
        };
        let receipt =
            tauri::async_runtime::spawn_blocking(move || publish(&root, capture, pixels, geometry))
                .await
                .map_err(|_| failure())??;
        eprintln!(
            "M2_RENDER_CAPTURE {}",
            serde_json::to_string(&receipt).map_err(|_| failure())?
        );
        Ok(receipt)
    }
}

#[cfg(target_os = "linux")]
fn surface_rgb(surface: gtk::cairo::Surface) -> Result<image::RgbImage, AppError> {
    use gtk::cairo::{Context, Format, ImageSurface};
    let source = ImageSurface::try_from(surface).map_err(|_| failure())?;
    let (width, height) = (source.width() as u32, source.height() as u32);
    if !valid_size(width, height) {
        return Err(failure());
    }
    // 先合成到不透明白底，统一Cairo原生端序及预乘alpha，避免误读为RGBA。
    let mut opaque =
        ImageSurface::create(Format::Rgb24, width as i32, height as i32).map_err(|_| failure())?;
    let context = Context::new(&opaque).map_err(|_| failure())?;
    context.set_source_rgb(1.0, 1.0, 1.0);
    context.paint().map_err(|_| failure())?;
    // 快照可能携带设备缩放，像素复制时抵消，不做第二次缩放。
    let (scale_x, scale_y) = source.device_scale();
    context.scale(scale_x, scale_y);
    context
        .set_source_surface(&source, 0.0, 0.0)
        .map_err(|_| failure())?;
    context.paint().map_err(|_| failure())?;
    drop(context);
    opaque.flush();
    let stride = opaque.stride() as usize;
    let data = opaque.data().map_err(|_| failure())?;
    Ok(image::RgbImage::from_fn(width, height, |x, y| {
        let offset = y as usize * stride + x as usize * 4;
        let pixel = u32::from_ne_bytes(
            data[offset..offset + 4]
                .try_into()
                .expect("Cairo RGB24像素"),
        );
        image::Rgb([(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8])
    }))
}

#[cfg(target_os = "linux")]
fn publish(
    root: &std::path::Path,
    capture: Capture,
    pixels: image::RgbImage,
    geometry: Geometry,
) -> Result<Receipt, AppError> {
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{Read, Seek, SeekFrom},
    };
    if root.exists() {
        let metadata = fs::symlink_metadata(root).map_err(|_| failure())?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(failure());
        }
    } else {
        fs::create_dir(root).map_err(|_| failure())?;
    }
    let path = root.join(format!("{}.png", capture.name()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .read(true)
        .create_new(true)
        .open(path)
        .map_err(|_| failure())?;
    let (width, height) = pixels.dimensions();
    image::DynamicImage::ImageRgb8(pixels)
        .write_to(&mut file, image::ImageFormat::Png)
        .map_err(|_| failure())?;
    file.sync_all().map_err(|_| failure())?;
    let bytes = file.metadata().map_err(|_| failure())?.len();
    file.seek(SeekFrom::Start(0)).map_err(|_| failure())?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer).map_err(|_| failure())?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(Receipt {
        capture: capture.name(),
        width,
        height,
        bytes,
        sha256: format!("{:x}", hash.finalize()),
        geometry,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_budget_and_capture_names_are_closed() {
        assert!(capture_allowed(
            "download-list-states",
            Capture::DownloadNarrowLight
        ));
        assert!(!capture_allowed("download-list-states", Capture::Viewer));
        assert!(!capture_allowed(
            "account-previews",
            Capture::DownloadNarrowDark
        ));
        assert!(!capture_allowed(
            "viewer-render",
            Capture::DownloadNarrowDark
        ));
        assert!(!capture_allowed("ordinary", Capture::DownloadNarrowLight));
        assert!(capture_allowed(
            "account-previews",
            Capture::AccountWideLight
        ));
        assert!(!capture_allowed("account-previews", Capture::Viewer));
        assert!(!capture_allowed("viewer-render", Capture::AccountWideLight));
        assert!(!capture_allowed("ordinary", Capture::AccountWideLight));
        for size in [(0, 1), (1, 0), (4097, 1), (1, 4097)] {
            assert!(!valid_size(size.0, size.1));
        }
        assert!(valid_size(4096, 4096));
        assert!(serde_json::from_str::<Capture>("\"../other\"").is_err());
        assert!(serde_json::from_str::<Capture>("\"viewer\"").is_ok());
        assert!(serde_json::from_str::<Capture>("\"downloadnarrowlight\"").is_ok());
        assert!(serde_json::from_str::<Capture>("\"downloadNarrowLight\"").is_err());
        let mut geometry = geometry();
        assert!(geometry.valid());
        geometry.x = f64::NAN;
        assert!(!geometry.valid());
    }

    fn geometry() -> Geometry {
        Geometry {
            x: 0.0,
            y: 0.0,
            width: 16.0,
            height: 12.0,
            viewport_width: 16.0,
            viewport_height: 12.0,
            clip_x: 0.0,
            clip_y: 0.0,
            clip_width: 16.0,
            clip_height: 12.0,
            dpr: 1.0,
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn publication_preserves_prior_files_and_refuses_linked_root() {
        use std::{fs, os::unix::fs::symlink};
        let base = std::env::temp_dir().join(format!(
            "animewallpaper-render-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&base).unwrap();
        let root = base.join("captures");
        let pixels = image::RgbImage::from_pixel(16, 12, image::Rgb([255, 0, 0]));
        let receipt = publish(&root, Capture::Viewer, pixels.clone(), geometry()).unwrap();
        assert_eq!((receipt.width, receipt.height), (16, 12));
        let original = fs::read(root.join("viewer.png")).unwrap();
        assert!(publish(&root, Capture::Viewer, pixels.clone(), geometry()).is_err());
        assert_eq!(fs::read(root.join("viewer.png")).unwrap(), original);
        let alias = base.join("alias");
        symlink(&root, &alias).unwrap();
        assert!(publish(&alias, Capture::Grid, pixels, geometry()).is_err());
        assert!(!root.join("grid.png").exists());
        fs::remove_dir_all(base).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn native_cairo_rgb24_pixels_keep_color_and_scale() {
        use gtk::cairo::{Context, Format, ImageSurface};
        let surface = ImageSurface::create(Format::Rgb24, 16, 12).unwrap();
        surface.set_device_scale(2.0, 2.0);
        let context = Context::new(&surface).unwrap();
        context.set_source_rgb(1.0, 0.0, 0.0);
        context.paint().unwrap();
        context.set_source_rgb(0.0, 1.0, 0.0);
        context.rectangle(4.0, 0.0, 4.0, 6.0);
        context.fill().unwrap();
        drop(context);
        let pixels = surface_rgb(surface.as_ref().clone()).unwrap();
        assert_eq!(pixels.dimensions(), (16, 12));
        assert_eq!(pixels.get_pixel(2, 6).0, [255, 0, 0]);
        assert_eq!(pixels.get_pixel(12, 6).0, [0, 255, 0]);
    }
}
