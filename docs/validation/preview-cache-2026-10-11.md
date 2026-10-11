# M1-03 有界预览内存缓存

日期：2026-10-11（Asia/Shanghai）。复用项目 Rust 1.99.0、Node 26.11.1、npm 12.2.0 与既有锁文件；无新增依赖、宿主工具或系统配置变更。

## 实现与预算边界

- `src-tauri/src/resources/cache.rs` 使用按最近读取／写入顺序淘汰的 LRU。压缩预览正文暂定上限 16 MiB，条目上限 128；两个条件同时约束，超限先淘汰最久未使用项。空正文和超过缓存预算的正文不进入缓存，也不淘汰已有有效项。
- 缓存键为 Rust provider 已校验的完整 HTTPS 预览 URL；含主机名，避免不同站点同图片 ID 共用正文。当前源站白名单不变，不接受 UI 输入 URL，不开放 Konachan CDN 或其他图片变体。
- 资源条目只保存来源和读取锁，取消原先每条资源永久持有正文的设计。同一标识的请求串行检查缓存；成功且通过 provider 大小／MIME／JPEG 签名验证的远端正文才可缓存。离线 SVG 从项目生成的来源读取，不占远端 LRU。
- 换查询或取消请求会撤销旧标识和旧代次读取，但保留有界 LRU；后续合法列表注册新标识后才能命中相同 URL。缓存 URL 本身不是有效资源标识。插入缓存与查询换代共用锁，拒绝过期查询回填。
- 仍保留 32 项资源请求背压、4 个网络额度、单远端正文 512 KiB 上限与已有超时。命中不占网络额度；响应返回独立正文副本，IPC 仍不传图片 Base64。

16 MiB 是缓存正文总字节预算，不含 URL／容器开销、在途响应、协议返回副本或 WebView 解码／GPU 内存，不能作为整个进程树峰值内存预算。此数值是原型起点，尚未通过 M1-05 Release 性能测量冻结。缓存仅存于当前进程，退出释放，不创建图片文件，不影响本地收藏／下载／壁纸／账号数据。

## 自动验证

新增 7 项离线测试，覆盖字节限额与读取更新 LRU、条目限额下连续千次插入、重复键替换和字节核算、不可缓存正文、跨查询复用且拒绝旧／伪造标识、过期查询不能覆盖缓存、并发命中返回独立副本。跨查询命中测试占满网络额度，以证明命中无需联网或等待网络队列。既有换查询取消等待请求／释放额度和队列背压测试保持通过。

- 49 项 Rust 离线测试通过（32 项单元测试、9 项账号模拟、8 项查询契约）。
- `npm run check`：0 错误／警告；`npm run test:grid`：3 项通过；`npm run build`：通过。
- 全目标／全特性严格 Clippy、rustfmt 和 `git diff --check` 通过。
- Linux 原生 Release 构建通过：`.tools/target/release/anime-wallpaper`。不代表 Flatpak／Mac 包验收。
- KDE／Wayland 真实 WebView：千条离线元数据的末尾滚动、离屏卸载、缩放锚点、刷新回到顶部及受控 SVG 解码回归通过。冒烟报告为 `passed: true, mode: offline, posts: 6, decoded: 6, stage: complete, alert: "", connection: offline`；posts／decoded 为最终挂载量，脚本另断言总元数据 1000。这只验证原有离线链路，远端 LRU 的复用与淘汰依据上面的 Rust 测试。

```bash
npm run check
npm run test:grid
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run tauri -- build --no-bundle -- --locked --offline
```

WebView 回归另以 `custom-protocol,smoke-test` 构建 debug 二进制，并运行 `ANIMEWALLPAPER_SMOKE=grid`。采用既有当前进程变量 `WEBKIT_DISABLE_DMABUF_RENDERER=1`；`XDG_CACHE_HOME`／`XDG_DATA_HOME`／`XDG_CONFIG_HOME` 指向项目 `.tools/runtime/preview-cache-2026-10-11/{cache,data,config}`。测试目录保留供后续回归，未改变系统驱动或全局 XDG 配置。完整构建／运行方法见[网格验证](virtual-grid-2026-10-10.md)，替换运行数据目录即可复现。

## 未完成项

后续同日已补充逐资源租约取消、失败重试和多租约共享传输的离线验证，见[生命周期记录](preview-cancellation-2026-10-11.md)。下文保留本轮缓存完成时的边界，不作为最新取消状态。

尚无磁盘 LRU／缓存索引／清理接口、临时文件提交、可见项优先级、逐资源取消、尺寸匹配预览和分批 decode 调度。此轮离线测试没有新增真实 CDN 冷请求／失败重试／并发去重的网络证据，没有帧轨迹或进程树资源测量，不宣称高刷或内存性能达标。Konachan、Flatpak、GNOME、Mac 与源站账号契约保持各自未完成状态，M1-03 保持部分完成。
