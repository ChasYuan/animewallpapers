# 真实 JPEG 冷热缓存与锁屏前置诊断（2026-10-12）

任务：M1-03／M1-05 部分、M5-03 验证工具。Linux x86_64、KDE 6.7.5 Wayland＋Xwayland、Tauri 2.12.2／项目 Rust 1.99.0，Node 26.11.1／npm 12.2.0。复用当前锁文件，无新增依赖、系统安装或宿主配置变更。

## 可见交互阻碍

既有 smoke 二进制在全新 `.tools/runtime/visibility-2026-10-12/baseline/` 下再次运行 `variants`：三张离线图片完成加载，窗口 `visible=true, minimized=true, focused=false`；show／unminimize／set_focus 调用成功，最终仍为 `passed=false, decoded=0, stage=offline-images-hidden-images3-loaded3-failed0`。

只读桌面查询获得：

- `qdbus6 org.kde.KWin /KWin org.kde.KWin.showingDesktop` 返回 `false`。
- Xwayland 测试窗口的 `_NET_WM_STATE` 为 `HIDDEN, FOCUSED`。
- `qdbus6 org.freedesktop.ScreenSaver /ScreenSaver org.freedesktop.ScreenSaver.GetActive` 返回 `true`。

当前锁屏是可见桌面验收的明确阻碍；图片加载但未经过 rAF 发布不能据此判定为生产渲染故障。未解锁、未修改安全设置，也没有证明解锁后一定恢复。之前的 hidden 回执保持原样，可见查看页／变体面板／标签补全／系统浏览器交互仍待复验。

新增 [check_desktop.py](../../scripts/check_desktop.py) 只查询当前锁屏状态：退出0为确认未锁屏、2为锁屏、3为未知（工具／会话不可访问、超时或非预期响应）。不输出会话地址或原始错误，不把未知当作可见。性能采样器在建立测量目录与启动进程前执行检查；未锁屏仍须由实际帧轨迹／窗口状态确认可见。该检查针对当前 Linux/KDE 工具环境，不冒充 GNOME 或 Mac 实测。

## 真实缓存链路：通过

新增 [WebView 场景](../../scripts/webview-cache-smoke.js)、[两进程采样器](../../scripts/measure_preview_cache.py)。采样器复制 smoke Release 二进制，使用全新专属 XDG 数据／配置／缓存目录，两个进程先后运行并共用测试磁盘缓存。每次按ID匿名API读取当前Safe元数据，再以新租约URL解码预览；不经过网格rAF、不操作查看页。

Rust测试专用计数器记录内存命中、磁盘命中、实际调用CDN读取次数及成功读取的预览字节数。不记录URL、图片ID或正文；不进入正常Release。失败读取只计尝试，不计成功字节。新租约URL加路径计数防止WebView图片缓存掩盖未经过Rust的读取。

首进程清理专属预览缓存并重新建立有效查询代次，然后冷读两张图片并各重复一次；第二个独立进程读取相同两图并各重复一次：

| 阶段 | 1270237（300×169） | 1262252（252×300） | Rust路径 |
| --- | --- | --- | --- |
| 冷读至解码 | 1025 ms，17816字节 | 416 ms，22205字节 | 各1次CDN，无缓存命中 |
| 首进程内存 | 1 ms | 2 ms | 各1次内存命中，0次CDN |
| 重启磁盘 | 5 ms | 4 ms | 各1次磁盘命中，0次CDN |
| 第二进程内存 | 1 ms | 1 ms | 各1次内存命中，0次CDN |

两个进程退出0，分别 `passed=true, posts=4, decoded=4`。全部租约逐项释放并验证失效，最后取消单图读取并恢复测试库原分级。磁盘2项、40021字节，正文SHA-256与SQLite索引摘要／字节数一致；两个进程前后的正文快照相同。脱敏回执及测试二进制摘要保存在 [JSON证据](preview-cache-live-2026-10-12.json)，不提交图片正文或缓存索引中的URL。

时间从设置受控图片资源至 `Image.decode()` 完成，包含Rust资源读取、协议响应和解码，不包含元数据HTTP请求；锁屏下时钟粒度与解码调度有局限。只有8个样本，没有p95／p99、进程树资源或滚动帧测量，不能冻结预算。第二进程仍联网读取元数据；“0次CDN”不表示整个应用离线可用。

## 复验命令

可见场景先检查桌面；锁屏／未知时停止可见验证：

```bash
python3 scripts/check_desktop.py
```

缓存场景允许hidden，但只验收读取／缓存／解码。需要当前桌面会话与匿名网络；选择全新目录，不覆盖已有数据：

```bash
npm run tauri -- build --no-bundle --features smoke-test -- --locked --offline
python3 scripts/measure_preview_cache.py --output .tools/runtime/preview-cache-live-<新批次>
npm run tauri -- build --no-bundle -- --locked --offline
```

仅子进程设置 `GDK_BACKEND=x11`、`WEBKIT_DISABLE_DMABUF_RENDERER=1` 和项目专属XDG目录。运行数据、图片缓存、复制的smoke二进制与日志保留在 `.tools/runtime/preview-cache-live-2026-10-12/`，供后续复核；清理仅限确认归本项目测试的目录，不处理日常数据、共享缓存或既有环境。

## 检查与验收边界

- Rust204项通过：165单元、9账号模拟、30查询契约。既有重启缓存测试新增路径计数断言；新失败读取测试确认不误计成功字节或缓存命中。
- `npm run test:validation` 6项通过，覆盖锁屏／未锁屏／未知／不可访问／超时、可见采样前置拒绝、无实际Rust路径回执拒绝和缓存文件损坏／额外正文拒绝；原性能统计6项通过。
- 当前真实锁屏会话调用性能采样器，确认以locked停止，未创建测量目录、未启动性能进程；没有借锁屏结果生成伪帧性能报告。
- Svelte零错误／警告、Vite构建、Rust fmt、全目标／全特性Clippy（警告视为错误）、缓存JS语法与Python编译检查通过。
- smoke Release与最终普通Linux原生Release构建通过。普通产物不启用smoke特性，未扩展生产IPC或资源范围。CI已加入离线验证工具测试，未推送或执行远端CI。
- 普通Release二进制检查未包含 `M0_SMOKE_START` 或 `preview_read_stats` 测试入口标识；用于复验的smoke副本保留在专属运行目录。
- 本轮无账号认证、源站写入、本地收藏／历史业务写入、Sample／JPEG高清变体／原图读取、下载或壁纸操作；测试库仅保存并恢复分级。

M1-03／M1-05保持未勾选：真实预览冷热链路已补证，完整任务竞争、下载竞争、普通浏览稳定性、启动／资源预算仍缺。可见交互、Konachan、AppImage实包、GNOME、Mac及整个应用验收均未提升。下一步在已解锁且实际可见的桌面复验variants／variants-live／tag-completion-api，再补普通浏览与资源预算。
