//! 完整.com原生会话的Rust传输端。独立进程、串行请求、有界帧；没有Cookie导出。
use crate::{
    core::{AppError, SearchSpec},
    site_access::{cancel_slot::CancelSlot, scratch::Scratch},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{Read, Write},
    os::fd::AsRawFd,
    os::unix::process::CommandExt,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

pub(crate) const COMMAND_LIMIT: usize = 8192;
pub(crate) const HEADER_LIMIT: usize = 512;
pub(crate) fn trace_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("ANIMEWALLPAPER_KONACHAN_TRACE").as_deref() == Ok("1"))
}
// 仅用于显式启用的有限复现：不输出URL、查询、响应正文或凭据。
pub(crate) fn trace(event: &'static str, value: u64) {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    if trace_enabled() && COUNT.fetch_add(1, Ordering::Relaxed) < 128 {
        eprintln!(
            "KONACHAN_TRACE pid={} event={event} value={value}",
            std::process::id()
        );
    }
}
pub(crate) fn unavailable() -> AppError {
    AppError::new(
        "access_session_closed",
        "Konachan访问会话已关闭或失效；请重新搜索并在验证窗口完成人工验证",
    )
}
fn host_missing() -> AppError {
    AppError::new(
        "native_host_missing",
        "Konachan原生浏览器宿主缺失或无法启动；请检查完整安装包或使用已验证的试用入口",
    )
}
fn host_path(executable: Option<std::ffi::OsString>) -> Result<std::path::PathBuf, AppError> {
    let path = std::path::PathBuf::from(executable.ok_or_else(host_missing)?);
    if !path.is_absolute() || !path.is_file() {
        return Err(host_missing());
    }
    Ok(path)
}
pub(crate) struct Request {
    pub id: u64,
    pub spec: SearchSpec,
    pub post_id: Option<u64>,
}
pub(crate) fn target(request: &Request) -> Result<reqwest::Url, AppError> {
    let mut url = super::list_url(&request.spec)?;
    if let Some(id) = request.post_id {
        if id == 0
            || id > 9_007_199_254_740_991
            || request.spec.page != 1
            || request.spec.limit != 1
            || !request.spec.tags.is_empty()
            || !request.spec.excluded_tags.is_empty()
        {
            return Err(AppError::contract());
        }
        let mut tags = format!("id:{id}");
        if let Some(rating) = request.spec.rating.tag() {
            tags.push(' ');
            tags.push_str(rating);
        }
        url.set_query(None);
        url.query_pairs_mut()
            .append_pair("limit", "1")
            .append_pair("tags", &tags);
    }
    Ok(url)
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Failure {
    Cancelled,
    Challenge,
    Network,
    LoadTimeout,
    FileLimit,
    Html,
    Protocol,
}
impl Failure {
    pub(crate) fn error(self) -> AppError {
        match self {
            Self::Cancelled => AppError::cancelled(),
            Self::Challenge => AppError::new(
                "challenge",
                "Konachan网站验证尚未通过，读取已暂停；请重新搜索后亲自完成验证，或在设置中结束会话",
            ),
            Self::Network => AppError::new(
                "network",
                "Konachan网页连接失败，读取已暂停；会话保留，请在网络恢复后重新搜索",
            ),
            Self::LoadTimeout => AppError::new(
                "access_timeout",
                "Konachan网页等待超时，读取已暂停；会话保留，可重新搜索或在设置中结束会话",
            ),
            Self::FileLimit => {
                AppError::new("response_too_large", "Konachan网页提取数据超出2MiB上限")
            }
            Self::Html => AppError::new(
                "html_layout_changed",
                "Konachan网页结构未通过读取校验，原会话保留",
            ),
            Self::Protocol => unavailable(),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Reply {
    pub id: u64,
    pub bytes: usize,
    pub error: Option<Failure>,
}
pub(crate) fn read_frame<T: DeserializeOwned>(
    reader: &mut impl Read,
    limit: usize,
) -> Result<T, AppError> {
    let mut prefix = [0; 4];
    reader.read_exact(&mut prefix).map_err(|_| unavailable())?;
    let size = u32::from_be_bytes(prefix) as usize;
    if size == 0 || size > limit {
        return Err(unavailable());
    }
    let mut body = vec![0; size];
    reader.read_exact(&mut body).map_err(|_| unavailable())?;
    serde_json::from_slice(&body).map_err(|_| unavailable())
}
pub(crate) fn write_frame<T: Serialize>(
    writer: &mut impl Write,
    value: &T,
    limit: usize,
) -> Result<(), AppError> {
    let body = serde_json::to_vec(value).map_err(|_| unavailable())?;
    if body.is_empty() || body.len() > limit {
        return Err(unavailable());
    }
    writer
        .write_all(&(body.len() as u32).to_be_bytes())
        .and_then(|_| writer.write_all(&body))
        .and_then(|_| writer.flush())
        .map_err(|_| unavailable())
}
pub(crate) fn read_reply(reader: &mut impl Read, id: u64) -> Result<Vec<u8>, AppError> {
    for _ in 0..16 {
        let reply: Reply = read_frame(reader, HEADER_LIMIT)?;
        if reply.id < id && reply.bytes == 0 && matches!(reply.error, Some(Failure::Cancelled)) {
            continue;
        }
        if reply.id != id
            || reply.bytes > super::super::MAX_METADATA_BYTES
            || (reply.error.is_some() && reply.bytes != 0)
        {
            return Err(unavailable());
        }
        if let Some(error) = reply.error {
            return Err(error.error());
        }
        let mut body = vec![0; reply.bytes];
        reader.read_exact(&mut body).map_err(|_| unavailable())?;
        return Ok(body);
    }
    Err(unavailable())
}
type Process = Arc<Mutex<Child>>;
struct Interruptible<'a, R> {
    reader: &'a mut R,
    active: &'a Active,
    deadline: std::time::Instant,
    cancel_started: Option<std::time::Instant>,
}
impl<R: Read + AsRawFd> Read for Interruptible<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if self.active.cancelled.load(Ordering::SeqCst) && self.cancel_started.is_none() {
                self.cancel_started = Some(std::time::Instant::now());
            }
            if self.active.revoked.load(Ordering::SeqCst)
                || self
                    .cancel_started
                    .is_some_and(|start| start.elapsed() >= Duration::from_secs(3))
                || std::time::Instant::now() >= self.deadline
            {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "native request cancelled",
                ));
            }
            let mut descriptor = libc::pollfd {
                fd: self.reader.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: descriptor来自本请求借用的管道，poll期间描述符仍保持打开。
            let ready = unsafe { libc::poll(&mut descriptor, 1, 100) };
            if ready > 0 {
                return self.reader.read(buffer);
            }
            if ready < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() != std::io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
        }
    }
}
fn terminate(child: &mut Child) {
    if child.try_wait().is_ok_and(|status| status.is_none()) {
        // 自有helper单独建组；同时结束其浏览器子进程，避免继承stdout导致取消后读管道不退出。
        if let Ok(pid) = i32::try_from(child.id()) {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
        let _ = child.kill();
    }
}
#[derive(Default)]
struct Active {
    cancelled: AtomicBool,
    revoked: AtomicBool,
    process: Mutex<Option<Process>>,
    control: Mutex<Option<(Arc<CancelSlot>, u64)>>,
}
impl Active {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Ok(control) = self.control.lock()
            && let Some((slot, id)) = control.as_ref()
        {
            slot.cancel(*id);
        }
    }
    fn revoke(&self) {
        self.cancel();
        self.revoked.store(true, Ordering::SeqCst);
        if let Ok(process) = self.process.lock()
            && let Some(process) = process.as_ref()
            && let Ok(mut child) = process.lock()
        {
            terminate(&mut child);
        }
    }
    fn attach(&self, process: Process) -> Result<(), AppError> {
        *self.process.lock().map_err(|_| unavailable())? = Some(process);
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(AppError::cancelled());
        }
        Ok(())
    }
}
struct Cancel(Arc<Active>, bool);
impl Drop for Cancel {
    fn drop(&mut self) {
        if self.1 {
            self.0.cancel();
        }
    }
}
struct Session {
    process: Process,
    input: ChildStdin,
    output: ChildStdout,
    sequence: u64,
    control: Arc<CancelSlot>,
    _scratch: Scratch,
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut child) = self.process.lock() {
            terminate(&mut child);
            let _ = child.wait();
        }
    }
}
impl Session {
    fn start(active: &Active) -> Result<Self, AppError> {
        let scratch = Scratch::new()?;
        let control = Arc::new(CancelSlot::create(&scratch.0)?);
        let path = host_path(std::env::var_os("ANIMEWALLPAPER_KONACHAN_ELECTRON"))?;
        std::fs::write(
            scratch.0.join("electron_host.cjs"),
            include_bytes!("../../site_access/electron_host.cjs"),
        )
        .map_err(|_| unavailable())?;
        std::fs::write(
            scratch.0.join("webpage_snapshot.js"),
            include_bytes!("../../site_access/webpage_snapshot.js"),
        )
        .map_err(|_| unavailable())?;
        let mut command = Command::new(path);
        // Electron不能继承Tauri AppImage的GTK／动态库／插件路径。
        // 随后再覆盖自有XDG目录，保留原有的临时内存会话隔离。
        crate::platform::restore_desktop_environment(&mut command, |key| std::env::var_os(key));
        command
            .arg(scratch.0.join("electron_host.cjs"))
            .arg(&scratch.0)
            .arg("site")
            .env_remove("ELECTRON_RUN_AS_NODE")
            .env_remove("NODE_OPTIONS")
            .env_remove("GDK_BACKEND")
            .env_remove("WEBKIT_DISABLE_DMABUF_RENDERER")
            .env_remove("CHROME_USER_DATA_DIR")
            .env_remove("CHROME_CONFIG_HOME");
        // 宿主仅使用自有XDG目录；不读日常浏览器配置或应用数据库。
        for (key, name) in [
            ("XDG_CONFIG_HOME", "config"),
            ("XDG_CACHE_HOME", "cache"),
            ("XDG_DATA_HOME", "data"),
            ("XDG_STATE_HOME", "state"),
        ] {
            let directory = scratch.0.join(name);
            std::fs::create_dir(&directory).map_err(|_| unavailable())?;
            command.env(key, directory);
        }
        let mut child = command
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if trace_enabled() {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .spawn()
            .map_err(|_| host_missing())?;
        let input = child.stdin.take().ok_or_else(unavailable)?;
        let output = child.stdout.take().ok_or_else(unavailable)?;
        let session = Self {
            process: Arc::new(Mutex::new(child)),
            input,
            output,
            sequence: 0,
            control,
            _scratch: scratch,
        };
        active.attach(session.process.clone())?;
        trace(
            "session_started",
            session
                .process
                .lock()
                .map_err(|_| unavailable())?
                .id()
                .into(),
        );
        Ok(session)
    }
    fn exchange(
        &mut self,
        spec: SearchSpec,
        post_id: Option<u64>,
        active: &Active,
    ) -> Result<Vec<u8>, AppError> {
        if active.cancelled.load(Ordering::SeqCst) {
            return Err(AppError::cancelled());
        }
        self.sequence = self
            .sequence
            .checked_add(1)
            .filter(|n| *n <= 4096)
            .ok_or_else(unavailable)?;
        *active.control.lock().map_err(|_| unavailable())? =
            Some((self.control.clone(), self.sequence));
        if active.cancelled.load(Ordering::SeqCst) {
            self.control.cancel(self.sequence);
        }
        let request = Request {
            id: self.sequence,
            spec,
            post_id,
        };
        // URL只由既有SearchSpec契约生成，页面没有调用本地命令的桥。
        write_frame(
            &mut self.input,
            &serde_json::json!({"id":request.id,"url":target(&request)?.as_str()}),
            COMMAND_LIMIT,
        )?;
        let mut input = Interruptible {
            reader: &mut self.output,
            active,
            // 原生宿主等待300秒，留出启动／回复余量，避免健康的超时回执被抢先当成协议故障。
            deadline: std::time::Instant::now() + Duration::from_secs(310),
            cancel_started: None,
        };
        loop {
            let body = read_reply(&mut input, self.sequence)?;
            if !active.cancelled.load(Ordering::SeqCst) {
                return Ok(body);
            }
            // 正常回执已在取消前开始发送，先排空，再等同一ID的取消确认，保持下一帧对齐。
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Rating, Site};
    #[test]
    fn missing_or_invalid_host_fails_without_selecting_a_legacy_backend() {
        for path in [
            None,
            Some("relative-electron".into()),
            Some("/missing/konachan-electron".into()),
        ] {
            assert_eq!(host_path(path).unwrap_err().code, "native_host_missing");
        }
        assert_eq!(
            host_path(Some("/bin/sh".into())).unwrap(),
            std::path::Path::new("/bin/sh")
        );
    }
    #[test]
    fn frame_and_reply_limits_identity_errors_and_truncation_fail_closed() {
        let mut prefix = std::io::Cursor::new((HEADER_LIMIT as u32 + 1).to_be_bytes());
        assert!(read_frame::<Reply>(&mut prefix, HEADER_LIMIT).is_err());
        assert_eq!(prefix.position(), 4);
        for (id, bytes, error) in [
            (2, 0, None),
            (1, super::super::super::MAX_METADATA_BYTES + 1, None),
            (1, 1, Some(Failure::Html)),
        ] {
            let mut data = Vec::new();
            write_frame(&mut data, &Reply { id, bytes, error }, HEADER_LIMIT).unwrap();
            assert!(read_reply(&mut data.as_slice(), 1).is_err());
        }
        let mut data = Vec::new();
        write_frame(
            &mut data,
            &Reply {
                id: 1,
                bytes: 3,
                error: None,
            },
            HEADER_LIMIT,
        )
        .unwrap();
        data.extend_from_slice(b"[]");
        assert!(read_reply(&mut data.as_slice(), 1).is_err());
        data.push(b' ');
        assert_eq!(read_reply(&mut data.as_slice(), 1).unwrap(), b"[] ");
        let mut data = Vec::new();
        write_frame(
            &mut data,
            &Reply {
                id: 1,
                bytes: 0,
                error: Some(Failure::Challenge),
            },
            HEADER_LIMIT,
        )
        .unwrap();
        assert_eq!(
            read_reply(&mut data.as_slice(), 1).unwrap_err().code,
            "challenge"
        );
    }
    #[test]
    fn all_pagination_literal_tags_and_id_queries_have_no_arbitrary_url_or_credentials() {
        let mut request = Request {
            id: 1,
            spec: SearchSpec::new(Site::Konachan, Rating::All, 2, 24),
            post_id: None,
        };
        let url = target(&request).unwrap();
        assert_eq!(url.host_str(), Some("konachan.com"));
        assert!(!url.query_pairs().any(|(key, _)| key == "tags"));
        request.spec.tags = vec!["landscape".into()];
        request.spec.excluded_tags = vec!["chibi".into()];
        assert_eq!(
            target(&request)
                .unwrap()
                .query_pairs()
                .find(|(key, _)| key == "tags")
                .unwrap()
                .1,
            "landscape -chibi"
        );
        request.spec.tags = vec!["rating:e".into()];
        assert!(target(&request).is_err());
        request.spec = SearchSpec::new(Site::Konachan, Rating::All, 1, 1);
        request.post_id = Some(42);
        assert_eq!(
            target(&request)
                .unwrap()
                .query_pairs()
                .find(|(key, _)| key == "tags")
                .unwrap()
                .1,
            "id:42"
        );
        request.post_id = Some(0);
        assert!(target(&request).is_err());
        request.spec.site = Site::Yandere;
        assert!(target(&request).is_err());
    }
    #[test]
    fn cancellation_before_and_after_process_attachment_kills_only_owned_process() {
        for before in [false, true] {
            let active = Arc::new(Active::default());
            let process = Arc::new(Mutex::new(
                Command::new("/bin/sleep").arg("30").spawn().unwrap(),
            ));
            let guard = Cancel(active.clone(), true);
            if before {
                drop(guard);
                assert!(active.attach(process.clone()).is_err());
            } else {
                active.attach(process.clone()).unwrap();
                drop(guard);
            }
            active.revoke();
            assert!(!process.lock().unwrap().wait().unwrap().success());
        }
    }
    #[test]
    fn cancellation_interrupts_a_pipe_even_if_another_writer_keeps_it_open() {
        use std::os::unix::net::UnixStream;
        let (_writer, mut reader) = UnixStream::pair().unwrap();
        let active = Arc::new(Active::default());
        let cancel = active.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            cancel.revoke();
        });
        let start = std::time::Instant::now();
        let mut input = Interruptible {
            reader: &mut reader,
            active: &active,
            deadline: start + Duration::from_secs(10),
            cancel_started: None,
        };
        assert!(input.read_exact(&mut [0]).is_err());
        assert!(start.elapsed() < Duration::from_secs(4));
        thread.join().unwrap();
    }
    #[test]
    fn session_reuses_one_child_for_two_correlated_pages_and_cleans_its_directory() {
        let script = r#"import sys,struct,json
from urllib.parse import urlsplit,parse_qs
for _ in range(2):
 n=struct.unpack('>I',sys.stdin.buffer.read(4))[0]
 request=json.loads(sys.stdin.buffer.read(n))
 assert set(request)=={'id','url'}
 url=urlsplit(request['url'])
 assert url.scheme=='https' and url.netloc=='konachan.com' and url.path=='/post'
 assert parse_qs(url.query)=={'page':[str(request['id'])],'limit':['24']}
 header=json.dumps({'id':request['id'],'bytes':2,'error':None}).encode()
 sys.stdout.buffer.write(struct.pack('>I',len(header))+header+b'[]')
 sys.stdout.buffer.flush()
"#;
        let mut child = Command::new("python3")
            .arg("-c")
            .arg(script)
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let process = Arc::new(Mutex::new(child));
        let active = Active::default();
        active.attach(process.clone()).unwrap();
        let scratch = Scratch::new().unwrap();
        let path = scratch.0.clone();
        let mut session = Session {
            process,
            input,
            output,
            sequence: 0,
            control: Arc::new(CancelSlot::create(&scratch.0).unwrap()),
            _scratch: scratch,
        };
        for page in 1..=2 {
            assert_eq!(
                session
                    .exchange(
                        SearchSpec::new(Site::Konachan, Rating::All, page, 24),
                        None,
                        &active
                    )
                    .unwrap(),
                b"[]"
            );
        }
        assert_eq!(session.sequence, 2);
        drop(session);
        assert!(!path.exists());
    }
    #[test]
    fn broker_cancelled_page_retains_verified_child_and_next_request_uses_same_process() {
        let scratch = Scratch::new().unwrap();
        let control = Arc::new(CancelSlot::create(&scratch.0).unwrap());
        let script = r#"import sys,struct,json,mmap,time
with open(sys.argv[1],'r+b') as f:
 control=mmap.mmap(f.fileno(),8)
 for _ in range(4):
  n=struct.unpack('>I',sys.stdin.buffer.read(4))[0]
  request=json.loads(sys.stdin.buffer.read(n)); i=request['id']
  if i==2:
   deadline=time.monotonic()+3
   while struct.unpack('=Q',control[:8])[0]!=i:
    assert time.monotonic()<deadline
    time.sleep(.005)
  if i==4:
   pass
  body=b'[]' if i not in (2,4) else b''
  header=json.dumps({'id':i,'bytes':len(body),'error':'cancelled' if i==2 else 'html' if i==4 else None}).encode()
  sys.stdout.buffer.write(struct.pack('>I',len(header))+header+body);sys.stdout.buffer.flush()
"#;
        let mut child = Command::new("python3")
            .arg("-c")
            .arg(script)
            .arg(scratch.0.join("cancel-id"))
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let broker = Arc::new(Broker {
            session: Mutex::new(Some(Session {
                process: Arc::new(Mutex::new(child)),
                input,
                output,
                sequence: 0,
                control,
                _scratch: scratch,
            })),
            ..Default::default()
        });
        let spec = || SearchSpec::new(Site::Konachan, Rating::All, 1, 24);
        assert_eq!(
            broker.exchange(spec(), None, &Active::default()).unwrap(),
            b"[]"
        );
        let active = Arc::new(Active::default());
        let cancelled = active.clone();
        let cancel = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            cancelled.cancel();
        });
        assert_eq!(
            broker.exchange(spec(), None, &active).unwrap_err().code,
            "cancelled"
        );
        cancel.join().unwrap();
        assert_eq!(
            broker
                .session
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .process
                .lock()
                .unwrap()
                .id(),
            pid
        );
        assert_eq!(
            broker.exchange(spec(), None, &Active::default()).unwrap(),
            b"[]"
        );
        assert_eq!(
            broker
                .exchange(spec(), None, &Active::default())
                .unwrap_err()
                .code,
            "html_layout_changed"
        );
        assert!(broker.session.lock().unwrap().is_some());
        broker.session.lock().unwrap().take();
    }
    #[test]
    fn native_recoverable_replies_keep_even_unverified_context_but_protocol_fault_releases_it() {
        let scratch = Scratch::new().unwrap();
        let path = scratch.0.clone();
        let control = Arc::new(CancelSlot::create(&scratch.0).unwrap());
        let script = r#"import sys,struct,json
for error in ['cancelled','challenge','network','load_timeout',None,'protocol']:
 prefix=sys.stdin.buffer.read(4)
 if len(prefix)!=4:break
 request=json.loads(sys.stdin.buffer.read(struct.unpack('>I',prefix)[0]))
 assert set(request)=={'id','url'}
 body=b'[]' if error is None else b''
 header=json.dumps({'id':request['id'],'bytes':len(body),'error':error}).encode()
 sys.stdout.buffer.write(struct.pack('>I',len(header))+header+body);sys.stdout.buffer.flush()
"#;
        let mut child = Command::new("python3")
            .arg("-c")
            .arg(script)
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let broker = Broker {
            session: Mutex::new(Some(Session {
                process: Arc::new(Mutex::new(child)),
                input,
                output,
                sequence: 0,
                control,
                _scratch: scratch,
            })),
            ..Default::default()
        };
        let spec = || SearchSpec::new(Site::Konachan, Rating::All, 1, 24);
        for code in ["cancelled", "challenge", "network", "access_timeout"] {
            assert_eq!(
                broker
                    .exchange(spec(), None, &Active::default())
                    .unwrap_err()
                    .code,
                code
            );
            let state = broker.session.lock().unwrap();
            let state = state.as_ref().expect("可恢复错误保留上下文");
            assert_eq!(state.process.lock().unwrap().id(), pid);
        }
        assert_eq!(
            broker.exchange(spec(), None, &Active::default()).unwrap(),
            b"[]"
        );
        assert_eq!(
            broker
                .exchange(spec(), None, &Active::default())
                .unwrap_err()
                .code,
            "access_session_closed"
        );
        assert!(broker.session.lock().unwrap().is_none());
        assert!(!path.exists());
    }
}
#[derive(Default)]
struct Broker {
    session: Mutex<Option<Session>>,
    active: Mutex<Option<Arc<Active>>>,
    epoch: AtomicU64,
    cleanup: Mutex<Option<std::thread::JoinHandle<()>>>,
}
impl Broker {
    fn exchange(
        &self,
        spec: SearchSpec,
        post_id: Option<u64>,
        active: &Active,
    ) -> Result<Vec<u8>, AppError> {
        let mut session = self.session.lock().map_err(|_| unavailable())?;
        let result = (|| {
            if active.cancelled.load(Ordering::SeqCst) {
                return Err(AppError::cancelled());
            }
            let exited =
                session.as_ref().is_some_and(|session| {
                    session.process.lock().ok().is_some_and(|mut child| {
                        child.try_wait().is_ok_and(|status| status.is_some())
                    })
                });
            if exited {
                session.take();
            }
            if session.is_none() {
                *session = Some(Session::start(active)?);
            }
            let current = session.as_mut().ok_or_else(unavailable)?;
            active.attach(current.process.clone())?;
            current.exchange(spec, post_id, active)
        })();
        // 合法错误帧保留同一原生上下文；协议故障、角色退出及显式结束仍回收。
        let keep_cancelled = result.as_ref().is_err_and(|error| {
            matches!(
                error.code,
                "cancelled"
                    | "challenge"
                    | "network"
                    | "access_timeout"
                    | "html_layout_changed"
                    | "response_too_large"
            )
        }) && !active.revoked.load(Ordering::SeqCst);
        if (result.is_err() && !keep_cancelled) || active.revoked.load(Ordering::SeqCst) {
            trace(
                "session_discarded",
                u64::from(active.revoked.load(Ordering::SeqCst)),
            );
            session.take();
        }
        if active.cancelled.load(Ordering::SeqCst) {
            Err(AppError::cancelled())
        } else {
            result
        }
    }
}
static BROKER: OnceLock<Arc<Broker>> = OnceLock::new();
static SLOT: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
pub(crate) fn close() {
    if let Some(broker) = BROKER.get() {
        broker.epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(active) = broker.active.lock()
            && let Some(active) = active.as_ref()
        {
            active.revoke();
        }
        // 先取走空闲会话再后台清理，旧清理线程不能撤销后来的新会话。
        // 忙碌会话已收到kill，拥有互斥锁的工作线程负责清理。
        if let Ok(mut slot) = broker.session.try_lock()
            && let Some(old) = slot.take()
            && let Ok(mut cleanup) = broker.cleanup.lock()
        {
            let previous = cleanup.take();
            *cleanup = Some(std::thread::spawn(move || {
                if let Some(previous) = previous {
                    let _ = previous.join();
                }
                drop(old);
            }));
        }
    }
}
pub(crate) fn shutdown() {
    close();
    if let Some(broker) = BROKER.get()
        && let Ok(mut slot) = broker.session.lock()
    {
        slot.take();
        if let Ok(mut cleanup) = broker.cleanup.lock()
            && let Some(cleanup) = cleanup.take()
        {
            let _ = cleanup.join();
        }
    }
}
pub(crate) async fn read(spec: &SearchSpec) -> Result<Vec<u8>, AppError> {
    read_request(spec, None).await
}
pub(crate) async fn read_post(id: u64, rating: crate::core::Rating) -> Result<Vec<u8>, AppError> {
    read_request(
        &SearchSpec::new(crate::core::Site::Konachan, rating, 1, 1),
        Some(id),
    )
    .await
}
async fn read_request(spec: &SearchSpec, post_id: Option<u64>) -> Result<Vec<u8>, AppError> {
    target(&Request {
        id: 1,
        spec: spec.clone(),
        post_id,
    })?;
    let broker = BROKER.get_or_init(|| Arc::new(Broker::default())).clone();
    let epoch = broker.epoch.load(Ordering::SeqCst);
    let permit = tokio::time::timeout(
        Duration::from_secs(5),
        SLOT.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(1)))
            .clone()
            .acquire_owned(),
    )
    .await
    .map_err(|_| AppError::new("busy", "Konachan上一请求正在退出，请稍后重试"))?
    .map_err(|_| unavailable())?;
    let cleanup = broker.cleanup.lock().map_err(|_| unavailable())?.take();
    let permit = if let Some(cleanup) = cleanup {
        // 取消等待时额度仍随清理任务保留，后续会话不会越过尚未结束的旧进程清理。
        tauri::async_runtime::spawn_blocking(move || {
            let _ = cleanup.join();
            permit
        })
        .await
        .map_err(|_| unavailable())?
    } else {
        permit
    };
    let active = Arc::new(Active::default());
    {
        let mut slot = broker.active.lock().map_err(|_| unavailable())?;
        if broker.epoch.load(Ordering::SeqCst) != epoch {
            return Err(AppError::cancelled());
        }
        *slot = Some(active.clone());
    }
    let mut cancel = Cancel(active.clone(), true);
    let spec = spec.clone();
    let work = tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        broker.exchange(spec, post_id, &active)
    });
    let result = tokio::time::timeout(Duration::from_secs(300), work)
        .await
        .map_err(|_| AppError::new("access_timeout", "Konachan验证等待超时；请重新搜索"))?
        .map_err(|_| unavailable())?;
    cancel.1 = false;
    if cancel.0.cancelled.load(Ordering::SeqCst) {
        Err(AppError::cancelled())
    } else {
        result
    }
}
