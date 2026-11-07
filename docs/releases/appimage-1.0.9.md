# animewallpapers 1.0.9 Linux x86_64 AppImage

- 详情下载区常驻展开，各版本按单列显示文件信息。
- 星级显示已确认评分。图片适应浏览区，长标签横向展开，画师、角色和作品等用类别色与图标区分。
- 当前图就绪后，后台逐张预取后续最多三张高清。手动翻图与后台补页复用同一目标页请求。
- 窗口配置保留同格式新增字段。磁盘缓存取得独占锁后检查版本，遇到较新格式时保留原件。

## 启动

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.9-x86_64.AppImage
./animewallpapers-1.0.9-x86_64.AppImage
```

无 FUSE 时加 `--appimage-extract-and-run`。应用自带 Electron 43.8.6，目标环境为 Linux x86_64，主要在 CachyOS／KDE 使用。系统库要求见附件 `native-requirements.txt`。记住登录依赖 Secret Service 和 `/usr/bin/secret-tool`。

## 升级和回退

先正常退出应用并备份数据目录及外部下载。随包数据位于 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。1.0.9 与 1.0.6 至 1.0.8 共用 SQLite schema 22。1.0.4 和 1.0.5 的 schema 21 会迁移到 22。回退到 schema 21 前需要恢复升级前的完整备份。

发行流程核对离线测试、上一发行版合成数据升级、提取后的包内容、worker 身份和上传附件摘要。包身份见 `manifest.json` 和 `SHA256SUMS`。普通 Electron／KDE 界面、真实账号和下载、预取性能及日常库升级待实机确认。运行时对应源码见 `appimage-runtime-sources-1.0.9.tar.gz`。
