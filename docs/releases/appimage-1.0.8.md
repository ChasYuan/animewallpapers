# animewallpapers 1.0.8 Linux x86_64 AppImage

- 详情显示页码和页内计数。加载相邻页时，当前图片的页内序号保持稳定。
- 详情的下载区集中展示默认画质、可选版本、文件信息和下载反馈。按 Ctrl／⌘＋S 下载默认画质。
- 搜索框跟随主列表显示标签、分级、筛选、排序和热门时段。手动编辑后按回车应用。
- 修复翻到页末时，预取下一页中断当前图片高清加载的问题。

## 启动

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.8-x86_64.AppImage
./animewallpapers-1.0.8-x86_64.AppImage
```

无 FUSE 时加 `--appimage-extract-and-run`。应用自带 Electron 43.8.6，目标环境为 Linux x86_64，主要在 CachyOS／KDE 使用。系统库要求见附件 `native-requirements.txt`。记住登录依赖 Secret Service 和 `/usr/bin/secret-tool`。

## 升级和回退

先正常退出应用并备份数据目录及外部下载。随包数据位于 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。1.0.8 与 1.0.7 使用相同的 SQLite schema 22。若回退到使用更早数据库版本的程序，先恢复升级前的完整备份。

发行流程运行完整离线检查并核对提取后的包内容、worker 身份和上传附件摘要。包身份见 `manifest.json` 和 `SHA256SUMS`。普通 Electron 界面、真实账号操作和实际下载待实机确认。运行时对应源码见附件 `appimage-runtime-sources-1.0.8.tar.gz`。
