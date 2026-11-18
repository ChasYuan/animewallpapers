# animewallpapers 1.0.12 · Linux x86_64 AppImage

两站的账号面板都支持「恢复已保存登录」。网络恢复或解锁系统钱包后，可在「登录遇到问题？」中重试。关闭恢复面板会取消本次恢复，并保留原先记住的账号。显式退出仍会关闭本站自动登录。

图库修复了高刷新率下停止滚轮后动画可能持续运行的问题。浏览器安全诊断改为首次查询时执行，启动期间省去一次运行时文件扫描。本机 4K／约 160 Hz 的短测没有显示整窗启动时间缩短。

## 启动与升级

下载 AppImage 和 `SHA256SUMS` 到同一目录。升级前正常退出旧版，备份数据目录和外部下载文件。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.12-x86_64.AppImage
./animewallpapers-1.0.12-x86_64.AppImage
```

无 FUSE 时可追加 `--appimage-extract-and-run`。包内提供 Electron 43.8.6，系统库见附件 `native-requirements.txt`。记住登录使用 Secret Service 和 `/usr/bin/secret-tool`。

1.0.12 沿用 1.0.11 的 SQLite schema 22 与数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。需要回退时，正常退出并启动保留的 1.0.11 AppImage。数据恢复步骤见附件 `UPGRADE_RECOVERY.md`，包体和业务进程身份见 `manifest.json`。
