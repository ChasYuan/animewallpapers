# M0-04 最小桌面原型验证

日期：2026-10-10，Asia/Shanghai。环境：本机 CachyOS x86_64、KDE／Wayland、Desktop GPU，硬件基准见 [KDE JSON](linux-kde-2026-10-10.json)。默认显示模式未切换，未采集帧轨迹。

## 实现与边界

Tauri 2.12.2＋Rust 1.99.0，Svelte 5.57.2＋TypeScript 6.0.3＋Vite 8.3.4。Rust 管理 HTTP、列表解析与图片资源；结构化 SearchSpec 限制 page 1–1000／limit 1–48，UI 一页 24 条。初始分级 All，站点／分级／模式切换即时开始新代次；暂不持久化设置。

默认离线模式使用 3 条已脱敏的 yande.re Safe 元数据和自绘 SVG。实时模式仅通过 Rust 请求，前端 CSP 不开放源站／CDN 网络。受控 `preview` 协议接收 opaque 标识，不接受文件路径或任意 URL，不通过 IPC 传 Base64。

列表请求最多 2 个并存（允许旧请求取消与新请求交接），预览并发 4、总处理槽 32，列表响应上限 2 MiB、单预览 512 KiB、资源表单页最多 48 项。预览字节缓存仅在本页；换查询清表并取消网络等待，解析在阻塞工作池，过期结果丢弃。这里是原型限额，不是 M1 冻结预算。

无搜索、详情、下载、本地收藏、SQLite、账号、安全存储或壁纸实现。网格仅有限单页，尚未实现长列表虚拟化或 120／60 Hz 性能回放。

## 实际检查

| 检查 | 本机结果 |
| --- | --- |
| `npm run check` | 0 errors、0 warnings |
| `npm run build` | Vite 生产构建成功 |
| `cargo fmt --check`（项目 wrapper） | 通过 |
| `cargo clippy --all-targets --all-features -- -D warnings`（locked、offline） | 通过 |
| `cargo test`（locked、offline） | 9 passed、0 failed |
| Tauri Linux 原生 Release（no-bundle、locked、offline） | 构建成功，`.tools/target/release/anime-wallpaper` |
| KDE WebView 离线冒烟 | `passed:true, posts:3, decoded:3` |
| KDE WebView 实时 Safe 冒烟 | `passed:true, posts:24, decoded:4`；仅首批预览解码计数，不表示 24 张全部解码 |
| Rust 双站匿名探测 | yande.re 200／3 条＋JPEG 17,816 字节；Konachan 403／access_restricted |
| GitHub Actions | 工作流已添加，未推送／远端执行；Linux／Mac CI 未宣称通过 |

离线测试覆盖：IPC 有界输入、unknown 不误判 Safe、JSON／HTML／403 错误分类、脱敏样本解析、资源域名／路径、分级过滤／去重、过期与伪造标识、换查询取消等待任务并释放额度、队列背压。

运行发现并修复：`convertFileSrc` 会 URL 编码整个标识，最初带 `/` 的标识与服务端资源表不能匹配。改为只含数字／站点名／连字符的 opaque 标识后，真实资源解码通过。

## 运行与复验

本机默认 WebKitGTK 渲染出现 `Failed to create GBM buffer ... Invalid argument`。使用当前进程 `WEBKIT_DISABLE_DMABUF_RENDERER=1` 后上述冒烟通过，依据 [Tauri 官方 Linux 图形文档](https://v2.tauri.app/develop/debug/linux-graphics/)。没有改驱动、系统设置或关闭 WebKit 沙箱；此兼容运行不证明硬件加速和目标性能。

```bash
npm run build
npm run rust -- build --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
ANIMEWALLPAPER_SMOKE=offline WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  XDG_CACHE_HOME="$PWD/.tools/runtime/cache" \
  XDG_DATA_HOME="$PWD/.tools/runtime/data" \
  XDG_CONFIG_HOME="$PWD/.tools/runtime/config" \
  timeout 45s .tools/target/debug/anime-wallpaper
```

实时复验将 `ANIMEWALLPAPER_SMOKE` 设为 `live`；只做匿名 Safe 列表及首批预览读取，不读取账号状态。测试在真实 WebView 内通过控件切换模式、检查 DOM 与 image naturalWidth，打印结构化结果后退出。`smoke-test` 是可选编译特性；默认 Release 不包含测试注入或退出命令。

## 未通过项

- Konachan 真实读取仍受限，无正常列表／CDN 样本，不启用猜测的 CDN 或 HTML 回退。
- 缺 Flatpak SDK／builder；现有 Release 是本机原生二进制，不是可分发 Flatpak。
- 缺 GNOME 会话与 Apple Silicon Mac／SDK，本轮未执行两端包构建或对应实机运行。
- 文件 Portal、安全存储、壁纸、账号契约与 120／60 Hz 测量未做；M0-02／03／05／06 保持未勾选。

M0-04 的最小工程、受控资源、IPC 和脱敏离线重放通过；M0 整体退出条件尚未满足。
