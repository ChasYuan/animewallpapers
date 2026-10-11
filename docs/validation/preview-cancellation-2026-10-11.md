# M1-03／M1-04 逐预览取消与挂载生命周期

日期：2026-10-11（Asia/Shanghai）。在同日[预览 LRU](preview-cache-2026-10-11.md)基础上推进；使用既有项目工具链和锁文件，无新增依赖或宿主配置变更。

## 实现

- 每次预览组件挂载通过 `acquire_preview` 从 Rust 申请独立租约，再设置受控图片 URL。原始列表标识不能直接读取正文；租约只引用当前查询已经注册的图片来源，不接受任意 URL 或本地路径。
- 组件卸载通过 `release_preview` 释放自己的租约。即使申请响应在卸载后才到达，也归还迟到租约；重新挂载申请另一租约，旧组件清理不会取消新组件。释放操作幂等，不因旧查询标识已清理而报错。
- Rust 每次读取同时监听查询换代和租约释放。离屏取消会丢弃等待锁、等待网络额度或正在传输的异步 future，并归还请求／网络额度。已经执行的同步缓存复制或已提交给 WebView 的正文不能强制撤回；WebView 自身的解码缓存也不由 Rust 租约直接管理。
- 成功远端响应进入缓存前同时核对查询和租约；释放后的租约不得回填。相同列表标识的多个租约共用读取锁和 LRU，成功正文可复用；失败不缓存，重新挂载可以重试。
- 租约注册表暂定全局最多 256 个，超限明确返回 busy；与原有 32 项资源请求、4 个网络额度和 16 MiB／128 条缓存预算分别约束。换查询清空租约注册表；数量预算仍待 M1-05 实测。
- 网格拆出 `Preview.svelte` 和可测试的挂载生命周期函数。失败状态归当前挂载，离屏后不保留历史失败集合。IPC 不传图片 Base64，未扩大 CSP、文件访问或远端页面权限。

## 验证

- Rust 共 56 项离线测试通过（39 项单元、9 项账号模拟、8 项查询契约），新增 7 项覆盖：旧释放不影响新挂载／禁止释放后回填、租约容量及换代清理、锁等待取消、网络额度等待取消、活动传输 future 被丢弃且额度回收、多个租约共享一次成功传输、失败不缓存及新挂载重试。
- 传输测试通过内部注入的异步服务替身执行真实调度／取消／缓存路径，不建立网络服务器、不请求源站。它验证 future 和额度回收，不能证明真实 CDN 已停止发送字节或连接立即关闭。
- `npm run test:preview`：4 项通过，覆盖已完成申请的卸载、IPC 迟到、快速重新挂载的乱序完成、申请失败与已卸载组件的隔离。`npm run test:grid`：原有 3 项通过。
- 类型检查 0 错误／警告，Vite 构建、rustfmt、全目标／全特性严格 Clippy 通过。GitHub Actions 已加入 `test:preview`，此轮未上传或触发远端 CI。
- Linux 原生 Release 构建通过，更新产物 `.tools/target/release/anime-wallpaper`；普通 Release 不含测试专用租约状态接口。
- KDE／Wayland 真实 WebView 千条离线场景通过：离屏后测试专用 IPC 确认原租约已移出 Rust 注册表；重新滚回首条取得不同资源 URL 并成功解码；末尾滚动、卸载、缩放锚点和刷新回顶部通过。最终报告：`passed: true, mode: offline, posts: 6, decoded: 6, stage: complete, alert: "", connection: offline`。6 为最终挂载／解码量，脚本另断言总元数据 1000。

最初用相同旧 URL 创建另一个 Image，WebView 返回加载成功，测试在 `grid-released-preview` 失败。该方法不能排除 WebKit 复用已解码图片，也未等待释放 IPC 完成；改为直接查询 Rust 租约状态后回归通过。状态接口仅在 `smoke-test` 构建中存在，不进入普通 Release 的命令集。

常规验证：

```bash
npm run check
npm run test:grid
npm run test:preview
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run tauri -- build --no-bundle -- --locked --offline
```

WebView：

```bash
npm run rust -- build --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
ANIMEWALLPAPER_SMOKE=grid WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  XDG_CACHE_HOME="$PWD/.tools/runtime/preview-lease-2026-10-11/cache" \
  XDG_DATA_HOME="$PWD/.tools/runtime/preview-lease-2026-10-11/data" \
  XDG_CONFIG_HOME="$PWD/.tools/runtime/preview-lease-2026-10-11/config" \
  timeout 55s .tools/target/debug/anime-wallpaper
```

专用 XDG 测试目录已创建并保留供后续回归；未更改全局路径、驱动或安全配置。

## 边界

后续同日已补充可见预览优先调度及滚动优先级更新，见[调度验证](preview-priority-2026-10-11.md)。下文保留本轮取消工作结束时的边界。

本轮没有新增真实源站／CDN 验证。可见项优先级、尺寸匹配预览、分批 decode、磁盘缓存／临时文件、长时间压力和进程树／帧轨迹测量尚缺。Linux 原生构建和 KDE 离线功能回归不能替代 Flatpak、GNOME、Mac 或 120／60 Hz 性能验收。M1-03／M1-04 保持部分完成，源站与平台阻碍不变。
