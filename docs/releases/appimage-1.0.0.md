# animewallpapers 1.0.0 AppImage

2026-10-31，首个 AppImage 交付包。界面使用正式产品名称；未上传或发布到远端。产物身份见 [manifest](manifest.json)，验证见 [本轮记录](../validation/appimage-polish-2026-10-31.json)。

## 启动

文件：`.tools/releases/animewallpapers-1.0.0-appimage/animewallpapers_1.0.0_amd64.AppImage`。

下载到其他位置后，赋予执行权限再打开：

```bash
chmod +x animewallpapers_1.0.0_amd64.AppImage
./animewallpapers_1.0.0_amd64.AppImage
# 没有可用 FUSE 时
./animewallpapers_1.0.0_amd64.AppImage --appimage-extract-and-run
```

本包基于当前 CachyOS x86_64 构建；包内 ELF 所需最高 glibc 版本为 **2.44**。已在本机 KDE／Wayland 验证两种启动方式，不代表旧版 Ubuntu／Debian、其他桌面或旧 CPU 兼容。需要覆盖其他发行版时，应使用对应最低基线重新构建，不能通过替换宿主 glibc 解决。

## 本次变化

- 下载记录移除常驻说明段落；画质、保存目录和启动核验放入“下载设置”，错误、进度和恢复操作仍保留。
- 主窗口保持主屏幕比例，以约一半屏幕面积居中打开。例如 1920×1080 屏幕约为 1358×764；使用逻辑尺寸适配缩放，最小尺寸仍为 400×400。
- “源站实时读取”“本地资料”改为“在线浏览”“我的图库”，正常连接不额外占一行。
- 详情精简评分、画质与文件信息文案，大小使用 KB／MB；标签保留原始搜索值，显示时用空格替代下划线，并以颜色和悬停提示区分类型。
- 标签与图片编号、页码、当前画质位于同一排。标题栏与帮助中的产品标识移除个人版限定。

## 数据与回退

AppImage 默认使用系统用户目录，标识保持 `io.github.ChasYuan.animewallpaper`。通常数据库位于 `~/.local/share/io.github.ChasYuan.animewallpaper/`，缓存位于 `~/.cache/io.github.ChasYuan.animewallpaper/`；自定义 XDG 目录时以环境设置为准。下载图片按应用中选定的目录保存。

仓库原试用仍由 `bash scripts/run-trial.sh` 启动，沿用 `.tools/trial-data` 与已选旧版本。本次没有切换该入口、迁移旧数据或改动旧包。新 AppImage 首次打开时看不到仓库试用收藏，并不表示旧数据被删除。

回退时关闭 AppImage 后使用原试用入口即可，两者数据独立。需要在同一数据目录更换版本时，先关闭全部窗口并备份整个数据目录及 SQLite 旁文件；本轮未新增数据库迁移，但不承诺任意旧版本能读取当前规则。

## 验证与边界

类型检查、完整前端／工具 16 组、Rust 默认与全特性回归、fmt、严格 Clippy、GTK 补丁检查与优化构建下的 2 项回归通过。合成数据浏览器检查了宽／窄详情布局和下载面板。两种 AppImage 启动各保持运行 15 秒，隔离数据库初始化、重开及事后完整性检查通过；这些不替代原生交互、窗口几何、高 DPI、账号、系统打开、长时间运行或跨发行版验收。

随交付目录保留第三方声明、许可原文、限定 MPL／glib 来源包和原生链接闭包的系统许可材料。后者不是 AppImage 全部动态模块的完整分发审计。既有 TinySPARQL 许可声明冲突与系统包许可原文缺项仍见[第三方声明](../THIRD_PARTY_NOTICES.md)，**不能将本包标为已完成对外分发许可审核**。本次未修改应用自身授权条款。

## 复现构建

沿用项目专用 Node／Rust 工具链，不安装宿主系统包：

```bash
export PATH="$PWD/.tools/pinned-node-bin:$PATH"
XDG_CACHE_HOME="$PWD/.tools/bundle-cache" npm run tauri -- build --bundles appimage -- --locked --offline
```

Cargo 依赖离线；首次 AppImage 打包仍需联网下载 Tauri 官方打包工具，保存在项目 `.tools/bundle-cache/tauri`。本轮未更改共享工具链、系统库或全局配置。
