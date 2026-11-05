//! Linux隔离续传原型；不接IPC、下载管理器或生产.part清理。
//! 不接管旧.part；检查点独占新目录，正文sync后才发布清单，失败材料保留。
//! 只恢复已完整核验过的有界Sample，片段重放进现有FileTransaction，不原地追加。
use super::{
    CHUNK_BYTES, FileFormat, FileReceipt, FileSpec, FileTransaction, FileVariant,
    directory::DirectoryGrant,
};
use crate::{
    core::{AppError, Site},
    providers::sample,
    storage::download_directory::DirectoryIdentity,
};
use reqwest::{
    StatusCode,
    header::{self, HeaderMap},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::Path,
};

const MAX_MANIFEST: u64 = 8192;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeBinding {
    task_id: i64,
    revision: u64,
    site: Site,
    post_id: u64,
    variant: String,
    format: FileFormat,
    total: u64,
    sha256: String,
    dimensions: (u32, u32),
    source_sha256: String,
    destination: DirectoryIdentity,
}

impl ResumeBinding {
    /// 调用方提供当轮已验证的API地址／完整正文摘要，不从持久清单接受来源或许可。
    pub fn new(
        spec: &FileSpec,
        revision: u64,
        source: &str,
        destination: &Path,
    ) -> Result<Self, AppError> {
        spec.filename()?;
        if spec.site != Site::Yandere
            || !matches!(spec.variant, FileVariant::Sample)
            || spec.format != FileFormat::Jpeg
            || spec.expected_bytes > sample::MAX_SAMPLE_BYTES as u64
            || revision == 0
        {
            return Err(invalid());
        }
        let source = sample::validate_url(source, spec.post_id)?;
        Ok(Self {
            task_id: spec.task_id.ok_or_else(invalid)?,
            revision,
            site: spec.site,
            post_id: spec.post_id,
            variant: "sample".into(),
            format: spec.format,
            total: spec.expected_bytes,
            sha256: spec.expected_sha256.clone().ok_or_else(invalid)?,
            dimensions: spec.expected_dimensions.ok_or_else(invalid)?,
            source_sha256: digest(source.as_str().as_bytes()),
            destination: DirectoryGrant::open(destination)?.identity()?,
        })
    }
    fn spec(&self) -> FileSpec {
        FileSpec {
            source_filename: None,
            site: self.site,
            post_id: self.post_id,
            variant: FileVariant::Sample,
            format: self.format,
            expected_bytes: self.total,
            expected_sha256: Some(self.sha256.clone()),
            expected_dimensions: Some(self.dimensions),
            task_id: Some(self.task_id),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    binding: ResumeBinding,
    etag: String,
    offset: u64,
    prefix_sha256: String,
    device: u64,
    inode: u64,
}

pub struct Checkpoint {
    manifest: Manifest,
    prefix: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResponseKind {
    Suffix,
    FullReplay,
}

impl Checkpoint {
    /// 独占发布；不覆盖既有目录／文件，崩溃后缺清单的片段不被认领。
    /// 阻塞文件I/O，异步调用方须放到spawn_blocking。
    pub fn create(
        path: &Path,
        binding: ResumeBinding,
        headers: &HeaderMap,
        prefix: &[u8],
    ) -> Result<Self, AppError> {
        validate_representation(headers)?;
        let etag = strong_etag(headers).ok_or_else(invalid)?;
        if prefix.is_empty()
            || prefix.len() as u64 >= binding.total
            || binding.total > sample::MAX_SAMPLE_BYTES as u64
            || single(headers, header::CONTENT_LENGTH) != Some(binding.total.to_string().as_str())
            || headers.contains_key(header::CONTENT_RANGE)
        {
            return Err(invalid());
        }
        DirectoryGrant::restore(&binding.destination)?;
        let parent = DirectoryGrant::open(path.parent().ok_or_else(invalid)?)?;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(path)
            .map_err(super::file_io_error)?;
        let root = DirectoryGrant::open(path)?;
        let access = root.access()?;
        let mut body = create_new(&access.join("prefix.bin"))?;
        body.write_all(prefix).map_err(super::file_io_error)?;
        body.sync_all().map_err(super::file_io_error)?;
        let metadata = body.metadata().map_err(super::file_io_error)?;
        let manifest = Manifest {
            version: 1,
            binding,
            etag,
            offset: prefix.len() as u64,
            prefix_sha256: digest(prefix),
            device: metadata.dev(),
            inode: metadata.ino(),
        };
        let encoded = serde_json::to_vec(&manifest).map_err(|_| invalid())?;
        if encoded.len() as u64 > MAX_MANIFEST {
            return Err(invalid());
        }
        let mut receipt = create_new(&access.join("manifest.json"))?;
        receipt.write_all(&encoded).map_err(super::file_io_error)?;
        receipt.sync_all().map_err(super::file_io_error)?;
        File::open(&access)
            .and_then(|file| file.sync_all())
            .map_err(super::file_io_error)?;
        File::open(parent.access()?)
            .and_then(|file| file.sync_all())
            .map_err(super::file_io_error)?;
        root.access()?;
        Self::load(path, &manifest.binding)
    }

    /// 独立的当前绑定必须来自调用方；不以清单路径恢复授权，不删除未知材料。
    pub fn load(path: &Path, expected: &ResumeBinding) -> Result<Self, AppError> {
        let root = DirectoryGrant::open(path)?;
        let access = root.access()?;
        let (encoded, _) = read_regular(&access.join("manifest.json"), MAX_MANIFEST)?;
        let manifest: Manifest = serde_json::from_slice(&encoded).map_err(|_| invalid())?;
        if manifest.version != 1
            || &manifest.binding != expected
            || manifest.offset == 0
            || manifest.offset >= expected.total
            || expected.total > sample::MAX_SAMPLE_BYTES as u64
            || !is_strong_etag(&manifest.etag)
        {
            return Err(invalid());
        }
        DirectoryGrant::restore(&expected.destination)?;
        let (prefix, metadata) = read_regular(&access.join("prefix.bin"), expected.total)?;
        if prefix.len() as u64 != manifest.offset
            || metadata.dev() != manifest.device
            || metadata.ino() != manifest.inode
            || digest(&prefix) != manifest.prefix_sha256
        {
            return Err(invalid());
        }
        root.access()?;
        Ok(Self { manifest, prefix })
    }

    pub fn offset(&self) -> u64 {
        self.manifest.offset
    }

    pub fn request_headers(&self) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ACCEPT_ENCODING,
            header::HeaderValue::from_static("identity"),
        );
        headers.insert(
            header::RANGE,
            format!(
                "bytes={}-{}",
                self.offset(),
                self.manifest.binding.total - 1
            )
            .parse()
            .expect("有界数字"),
        );
        headers.insert(
            header::IF_RANGE,
            self.manifest.etag.parse().expect("已验证ASCII强ETag"),
        );
        headers
    }

    /// 仅接受请求的完整后半段；416／重定向／认证失败都不能推断为已完成。
    pub fn response_kind(
        &self,
        status: StatusCode,
        headers: &HeaderMap,
        bytes: usize,
    ) -> Result<ResponseKind, AppError> {
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            return Err(AppError::new(
                "download_resume_unsatisfied",
                "范围不可满足，保留检查点并先核验完整文件",
            ));
        }
        validate_representation(headers)?;
        let total = self.manifest.binding.total;
        let expected_bytes = match status {
            StatusCode::OK if !headers.contains_key(header::CONTENT_RANGE) => total,
            StatusCode::PARTIAL_CONTENT => {
                let range = format!("bytes {}-{}/{}", self.offset(), total - 1, total);
                if single(headers, header::CONTENT_RANGE) != Some(range.as_str())
                    || strong_etag(headers).as_deref() != Some(self.manifest.etag.as_str())
                {
                    return Err(invalid());
                }
                total - self.offset()
            }
            _ => return Err(invalid()),
        };
        if bytes as u64 != expected_bytes
            || headers.contains_key(header::CONTENT_LENGTH)
                && single(headers, header::CONTENT_LENGTH)
                    != Some(expected_bytes.to_string().as_str())
        {
            return Err(invalid());
        }
        Ok(if status == StatusCode::OK {
            ResponseKind::FullReplay
        } else {
            ResponseKind::Suffix
        })
    }

    /// 回放的是已核验的内存快照；取消时现有事务清理新.part，检查点仍保留。
    /// 完成／未知提交后也保留检查点，由调用方先核验目标，不自动重试或覆盖。
    pub async fn complete(
        self,
        status: StatusCode,
        headers: &HeaderMap,
        body: &[u8],
    ) -> Result<(ResponseKind, FileReceipt), AppError> {
        let kind = self.response_kind(status, headers, body.len())?;
        let mut transaction = self.begin(kind).await?;
        for chunk in body.chunks(CHUNK_BYTES) {
            transaction.write(chunk).await?;
        }
        let receipt = transaction.commit().await?;
        Ok((kind, receipt))
    }

    async fn begin(&self, kind: ResponseKind) -> Result<FileTransaction, AppError> {
        let identity = self.manifest.binding.destination.clone();
        let grant = tokio::task::spawn_blocking(move || DirectoryGrant::restore(&identity))
            .await
            .map_err(|_| invalid())??;
        let mut transaction =
            FileTransaction::start_approved(grant, self.manifest.binding.spec()).await?;
        if kind == ResponseKind::Suffix {
            for chunk in self.prefix.chunks(CHUNK_BYTES) {
                transaction.write(chunk).await?;
            }
        }
        Ok(transaction)
    }
}

fn single(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    if headers.get_all(&name).iter().count() != 1 {
        return None;
    }
    headers.get(&name)?.to_str().ok()
}
pub fn strong_etag(headers: &HeaderMap) -> Option<String> {
    let value = single(headers, header::ETAG)?;
    is_strong_etag(value).then(|| value.to_owned())
}
fn is_strong_etag(value: &str) -> bool {
    (2..=256).contains(&value.len())
        && value.starts_with('"')
        && value.ends_with('"')
        && value.as_bytes()[1..value.len() - 1]
            .iter()
            .all(|byte| *byte == 0x21 || (0x23..=0x7e).contains(byte))
}
fn validate_representation(headers: &HeaderMap) -> Result<(), AppError> {
    if single(headers, header::CONTENT_TYPE).is_none_or(|value| {
        !value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case("image/jpeg")
    }) || headers.contains_key(header::CONTENT_ENCODING)
        && single(headers, header::CONTENT_ENCODING) != Some("identity")
    {
        return Err(invalid());
    }
    Ok(())
}
fn create_new(path: &Path) -> Result<File, AppError> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(super::file_io_error)
}
fn read_regular(path: &Path, maximum: u64) -> Result<(Vec<u8>, fs::Metadata), AppError> {
    let before = fs::symlink_metadata(path).map_err(super::file_io_error)?;
    if !before.is_file()
        || before.file_type().is_symlink()
        || before.nlink() != 1
        || before.len() > maximum
    {
        return Err(invalid());
    }
    // 避免检查后被换成链接或FIFO导致越界读取／阻塞；打开后仍核对同一普通文件。
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(super::file_io_error)?;
    let opened = file.metadata().map_err(super::file_io_error)?;
    if !opened.is_file()
        || opened.nlink() != 1
        || opened.dev() != before.dev()
        || opened.ino() != before.ino()
    {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    (&file)
        .take(maximum + 1)
        .read_to_end(&mut bytes)
        .map_err(super::file_io_error)?;
    let after = fs::symlink_metadata(path).map_err(super::file_io_error)?;
    let read = file.metadata().map_err(super::file_io_error)?;
    if bytes.len() as u64 > maximum
        || bytes.len() as u64 != opened.len()
        || after.dev() != opened.dev()
        || after.ino() != opened.ino()
        || after.len() != opened.len()
        || after.nlink() != 1
        || [before, opened, read].iter().any(|metadata| {
            metadata.mtime() != after.mtime()
                || metadata.mtime_nsec() != after.mtime_nsec()
                || metadata.ctime() != after.ctime()
                || metadata.ctime_nsec() != after.ctime_nsec()
        })
    {
        return Err(invalid());
    }
    Ok((bytes, after))
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn invalid() -> AppError {
    AppError::new(
        "download_resume_contract",
        "恢复绑定、片段或响应不符，保留原文件并停止续传",
    )
}

#[cfg(test)]
mod tests;
