//! 仅生成本项目专属容量夹具；JPEG注释增加文件字节，不模拟复杂像素解码。
use anime_wallpaper::{providers::sample::MAX_ORIGINAL_JPEG_BYTES, storage::Database};
use image::GenericImageView;
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use std::{fs, io::Write, path::Path};

const PROTOCOL: &str = "ANIMEWALLPAPER_BACKUP_SCALE_V1";
const APP: &str = "io.github.ChasYuan.animewallpaper";

fn padded_jpeg(target: usize) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut raw = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::new(32, 24))
        .write_to(&mut raw, image::ImageFormat::Jpeg)?;
    let raw = raw.into_inner();
    let mut remaining = target.checked_sub(raw.len()).ok_or("small_target")?;
    if remaining < 4 || target > MAX_ORIGINAL_JPEG_BYTES {
        return Err("invalid_fixture_size".into());
    }
    let mut bytes = Vec::with_capacity(target);
    bytes.extend_from_slice(&raw[..2]);
    while remaining > 0 {
        let mut segment = remaining.min(usize::from(u16::MAX) + 2);
        let rest = remaining - segment;
        if (1..4).contains(&rest) {
            segment -= 4 - rest;
        }
        let length = u16::try_from(segment - 2)?;
        bytes.extend_from_slice(&[0xff, 0xfe]);
        bytes.extend_from_slice(&length.to_be_bytes());
        bytes.resize(bytes.len() + segment - 4, b'A');
        remaining -= segment;
    }
    bytes.extend_from_slice(&raw[2..]);
    if bytes.len() != target
        || image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg)?.dimensions()
            != (32, 24)
    {
        return Err("invalid_padded_jpeg".into());
    }
    Ok(bytes)
}

fn directory(path: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        return Err("expected_dedicated_root_and_count".into());
    }
    let root = Path::new(&args[1]);
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../.tools/runtime")
        .canonicalize()?;
    let count: u32 = args[2].parse()?;
    if ![2, 8].contains(&count)
        || !root.is_absolute()
        || root.canonicalize()? != root
        || root.parent() != Some(runtime.as_path())
        || !root
            .file_name()
            .and_then(|v| v.to_str())
            .is_some_and(|v| v.starts_with("backup-scale-"))
    {
        return Err("dedicated_backup_scale_root_required".into());
    }
    let body = padded_jpeg(MAX_ORIGINAL_JPEG_BYTES)?;
    let checksum = format!("{:x}", Sha256::digest(&body));
    let data = root.join("data");
    directory(&data)?;
    let data = data.join(APP);
    directory(&data)?;
    let images = data.join("saved-previews");
    directory(&images)?;
    let database = data.join("wallpaper.sqlite3");
    drop(Database::open(&database).map_err(|e| std::io::Error::other(e.code))?);
    let mut connection = Connection::open(&database)?;
    let transaction = connection.transaction()?;
    for id in 1..=count {
        let path = images.join(format!("yandere-{id}-original.jpg"));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        file.write_all(&body)?;
        file.sync_all()?;
        transaction.execute("INSERT INTO downloads(task_id,site,post_id,destination,state,expected_bytes,committed_bytes,sha256,width,height,variant,format,needs_verification) VALUES(?1,'yandere',?1,?2,'completed',?3,?3,?4,32,24,'original','jpeg',0)",params![id,path.to_str().ok_or("fixture_path")?,body.len() as i64,checksum])?;
    }
    transaction.commit()?;
    drop(connection);
    fs::File::open(&database)?.sync_all()?;
    fs::File::open(&images)?.sync_all()?;
    println!(
        "{}",
        serde_json::json!({"protocol":PROTOCOL,"count":count,"bytesPerFile":body.len(),
        "totalBytes":u64::from(count)*body.len() as u64,"sha256":checksum,"width":32,"height":24})
    );
    Ok(())
}

fn main() {
    if run().is_err() {
        eprintln!("backup_scale_fixture_rejected");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padded_comments_keep_jpeg_exact_size_and_dimensions() {
        for size in [4096, 65537, 65538, 131075] {
            let bytes = padded_jpeg(size).unwrap();
            assert_eq!(bytes.len(), size);
            assert!(bytes.starts_with(&[0xff, 0xd8, 0xff, 0xfe]));
            assert!(bytes.ends_with(&[0xff, 0xd9]));
        }
        assert!(padded_jpeg(1).is_err());
        assert!(padded_jpeg(MAX_ORIGINAL_JPEG_BYTES + 1).is_err());
    }
}
