# M1-03／M1-04 有界加载解码与分批显示

日期：2026-10-11（Asia/Shanghai）。接续[可见优先调度](preview-priority-2026-10-11.md)，使用既有 Svelte／TypeScript、项目 Rust 和锁文件；无新增依赖或宿主配置修改。

## 实现与预算边界

- `preview-queue.ts` 为当前窗口共享加载／解码队列。最多 4 个活动任务，任务总数上限 256（包含等待、活动、已解码待显示）；可见项优先，同级保持顺序。新预取只有在活动预取少于 1 个时进入；已经开始的任务升降级不重启，降级可能暂时超过该预取限额。
- 等待中的任务不调用 Rust 申请租约，也不设置图片 src；获得前端额度后才开始受控资源读取，减少 WebView 集中发起资源请求。队列满会显示预览失败，不扩展队列。Rust 原有网络／请求／租约和正文缓存限额继续独立约束。
- `Preview.svelte` 使用同一个 DOM img 进行加载、`decode()` 和显示，解码成功之前保持透明占位。成功结果进入 animation frame 队列，每次回调最多显示 2 张，可见结果优先；不创建第二个相同 URL 的 Image、不传 Base64。
- 滚动同时更新前端任务优先级与已申请的 Rust 租约优先级。离屏取消移除等待或待显示结果，撤销空的待处理 frame；取消活动任务立即释放租约并清除 img src，迟到的成功／失败不更新已卸载组件。
- 活动加载／解码取消后保留前端额度，直到原 Promise 实际返回。AbortSignal 在这里用于协作取消，不宣称可以强制停止 WebView 原生解码；不会因连续取消而提前归还额度、启动越来越多任务。解码失败释放租约并显示预览失败，重新挂载可重试。
- `preview.ts` 的生命周期函数已改为队列运行／显式释放接口；仍覆盖 IPC 返回前卸载及旧响应不影响新挂载。

4 个任务和每回调 2 张是原型预算。它限制应用启动的任务与显示更新，不能作为 WebView 内部解码线程、GPU 工作量、整个进程树内存或高刷帧耗时预算。

## 验证

- `npm run test:preview`：12 项通过。保留原 4 项挂载／迟到 IPC／乱序／失败隔离场景，新增 8 项覆盖活动上限与可见优先、预取限额及提升、等待取消与优先级变化、每帧分批／可见先显示、活动取消保留额度、待显示结果取消／失败恢复、总容量与恢复、解码阶段取消／失败的租约释放。
- `npm run test:grid`：3 项通过。`npm run check`：0 错误／警告；Vite 构建通过。
- Rust 原有 64 项离线测试、rustfmt、全目标／全特性严格 Clippy 回归通过。本轮没有修改 Rust 调度或源站契约。
- `npm run tauri -- build --no-bundle -- --locked --offline` 通过，生成本机 Linux Release 可执行文件 `.tools/target/release/anime-wallpaper`；未生成或验收 Flatpak／Mac 安装包。
- KDE／Wayland 真实 WebView 千条离线回归通过：必须同时满足 `data-decoded=true`、加载完成和有效尺寸才计入解码结果；MutationObserver 检查显示状态更新批次，每批不超过 2 张且确实发生。可见／预取更新、原租约保持、离屏撤销、重新挂载、缩放和刷新回顶部均通过。最终报告 `passed: true, mode: offline, posts: 6, decoded: 6, stage: complete, alert: "", connection: offline`，总元数据另断言 1000。

MutationObserver 断言用于验证应用分批更新，不是帧轨迹／掉帧测量；此轮没有新增真实源站或 CDN 冷请求验证。

常规检查命令继续见 [README](../../README.md)。WebView 按[生命周期验证](preview-cancellation-2026-10-11.md)先构建 `custom-protocol,smoke-test`，采用 `ANIMEWALLPAPER_SMOKE=grid`，专用 XDG 目录为 `.tools/runtime/preview-decode-2026-10-11/{cache,data,config}`。继续只在当前进程使用 `WEBKIT_DISABLE_DMABUF_RENDERER=1`，没有更改全局 XDG、桌面或驱动配置；目录保留用于后续回归。

## 未完成项

按显示尺寸选择预览、磁盘缓存／临时文件、真实慢网／下载竞争、30 分钟稳定性、启动／进程树资源与 120／60 Hz 帧轨迹仍待验证。分批解码基础链路通过不能证明 GPU 加速或高刷达标，也不能代替 Flatpak、GNOME 或 Mac 验收。M1-03／M1-04 保持部分完成，源站与账号阻碍不变。
