# AppImage 构建

以下Tauri／GTK容器流程仅用于旧1.0.1–1.0.3源码检查点重现，不能用于当前1.0.4。当前统一目录交付使用`npm run build:desktop`及`scripts/package_desktop.py`，见[开发指南](../../docs/DEVELOPMENT.md)。保留这些工具供旧包审计，不恢复已退役外壳。

正式产物进入 `releases/<版本>/`；构建、验证和源码下载仅使用 `.tools/appimage-build/`。两个 Containerfile 分别锁定 Ubuntu 22.04 与 Alpine 3.21 基础镜像摘要，不安装或替换宿主 GTK、glibc、FUSE 或系统编译工具。

`podman.sh` 把 rootless Podman 的镜像存储、运行目录和临时目录限定在项目内。首次构建需要允许容器网络下载；应用编译、测试使用已有 Rust/npm 缓存和 `--network=none`。运行测试必须使用 `--userns=keep-id`，不能以容器 root 运行目录写权限测试。

## 构建与审计顺序

1. 把锁定源码、项目专用 Node/Rust 工具链、离线依赖缓存复制到 `work/`，只将这个工作副本挂载为 `/workspace`。
2. `Containerfile` 使用官方 GTK 3.24.52 原档案，核验 SHA-256 后以 `tracker3=false` 构建，保留 X11/Wayland。此配置只影响容器。
3. `Runtime.Containerfile` 从固定提交构建静态 musl AppImage runtime，核验 libfuse/squashfuse 源码哈希。禁用 libfuse 辅助程序安装，构建不需要创建设备节点。保留原始档案、实际配方和匹配 Alpine 源码补丁。
4. 运行 `build-in-container.sh`：Rust 格式、完整默认／全特性测试、严格 Clippy、普通 Release AppImage。运行时路径通过 `LDAI_RUNTIME_FILE` 指定，工具采用免 FUSE 启动。
5. `prepare_appdir.py` 替换 AppRun，去掉未使用的 GI typelib 和 TIFF/JBIG 链；删除库前检查反向依赖。`audit_bundle.py` 比对每个 ELF 的 `.text` 与容器原文件，拒绝未知来源、超过 GLIBC 2.35 的符号、私有 glibc ABI、包外链接及被排除的文件。非 ELF 资源也绑定来源。
6. `collect_sources.py` 按审计中的精确 Ubuntu 源包版本下载 `.dsc`、上游档案和发行版补丁，保存包版权原文与引用的 common-licenses。另附 GTK、AppImage runtime、MPL Rust 和补丁 glib 对应源码。
7. 把许可证装入 AppDir，再用 linuxdeploy 附带的 appimagetool 和自建 runtime 重打包；验证最终包的哈希、普通程序身份、解包内容和启动行为。
8. 记录实际通过的基线／桌面验证及尚未覆盖的平台，生成交付清单与校验文件后移入全新版本目录。不能把完成编译等同于所有发行版验收。

打包工具会把 WebKit 的 `/usr` 前缀改成相对路径；AppRun 进入包内 `usr/` 后启动，正式 WebKit 不能依赖开发环境变量覆盖。Ubuntu Xvfb 测试容器使用 `--init`，避免 `xvfb-run` 作为 PID 1 时丢失就绪信号。`probe_startup.py` 使用全新 XDG 目录、检查 WebKit 子进程和数据库，不关闭 WebKit 沙箱。

## 库替换与重建

AppImage 没有加密、签名强制或库替换限制。`./程序.AppImage --appimage-extract` 后，可替换 `squashfs-root/usr/lib/` 中兼容 ABI 的动态库，运行 `squashfs-root/AppRun`。GTK 使用 `Containerfile` 中的配置；发行版源包通过 `dpkg-source -x 文件.dsc` 展开，具体构建规则在源包 `debian/` 中。运行时可按随包 `Runtime.Containerfile` 和源码重建，再用 `appimagetool --runtime-file runtime-x86_64 AppDir 输出.AppImage` 替换。

生成目录可以在确认不再需要编译缓存后单独清理；保留 `releases/` 正式包及其源码材料。不要用全局 Podman 清理命令删除其他项目的镜像，也不要清理宿主共享工具或用户业务数据。

## Konachan随包运行时（1.0.4开发中）

选择官方Electron43.8.6 Linux x64档案，与应用一起更新，不在用户机器自动下载或搜索系统Electron。版本、官方地址与SHA-256锁在`electron-runtime.json`；`electron_runtime.py --archive <已下载档案> --appdir <新AppDir>`离线校验并装入`usr/lib/animewallpapers/konachan-electron/`，保留`LICENSE`及`LICENSES.chromium.html`。不从本机`/usr/lib/electron43`复制分发材料。更新需更改锁定记录，并重新验证真实会话、沙箱、ABI与许可材料。

构建容器设置`ANIMEWALLPAPER_ELECTRON_ARCHIVE`为工作副本内档案路径；构建脚本装入运行时，审计通过`--electron-archive`重新核对每个包内字节、模式与完整文件集，再执行既有ELF ABI检查。AppRun强制选择包内`launch`，Rust恢复桌面库／插件环境后覆盖临时XDG；Electron仍只有网页角色权限。

AppImage不能提供root所有的setuid helper。`launch`使用`--disable-setuid-sandbox`，保留`app.enableSandbox()`与renderer sandbox，依赖系统允许非特权用户命名空间；不使用`--no-sandbox`，受限平台保留失败。已在KDE/Wayland本地合成路径确认renderer独立user namespace、Seccomp及NoNewPrivs；尚未验证正式AppImage。Ubuntu22.04既有容器缺`libnspr4.so`、`libnss3.so`、`libnssutil3.so`、`libsmime3.so`与`libasound.so.2`，仍需在隔离配方内补齐并重新审计，不更改宿主系统库。

官方依据：[预构建包分发](https://www.electronjs.org/docs/latest/tutorial/application-distribution)、[沙箱及更新责任](https://www.electronjs.org/docs/latest/tutorial/sandbox)、[43.8.6发行记录](https://github.com/electron/electron/releases/tag/v43.8.6)。功能开发优先，运行时剩余验收不阻塞独立功能。

## 文件监视资源不足时

Tauri CLI 2.12.1 在初始化 Rust 接口时也会监视 Cargo.toml，即使是正式 build。1.0.2 本机遇到系统监视额度不足，未改宿主 sysctl：使用 `build-in-container.sh --verified-baseline` 直接以普通 `custom-protocol` 特性编译，再通过 `rebuild_verified_appdir.py` 逐项核对冻结基线的 ELF、资产与链接后复制到全新 AppDir，仅替换应用、图标、声明及 Secret Service 助手。`ANIMEWALLPAPER_BASELINE_APPDIR` 和 `ANIMEWALLPAPER_BASELINE_AUDIT` 必须指向同一已验证基线。之后重新执行完整包来源／ABI 审计、源码材料收集与最终封装；不把旧包启动证据直接算给新包。
