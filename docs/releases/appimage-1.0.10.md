# animewallpapers 1.0.10 Linux x86_64 AppImage

详情评分栏只保留星级、同步和取消评分。同步读取源站最新评分。上次提交结果未定时，先核验是否已生效，源站仍是原评分才补交一次。状态通过同步按钮的加载动效和悬停提示显示。

## 启动

```bash
sha256sum -c SHA256SUMS
./animewallpapers-1.0.10-x86_64.AppImage
```

无 FUSE 时追加 `--appimage-extract-and-run`。应用自带 Electron 43.8.6，目标环境为 Linux x86_64，主要在 CachyOS／KDE 使用。系统库见 `native-requirements.txt`。记住登录依赖 Secret Service 和 `/usr/bin/secret-tool`。

## 升级和回退

正常退出并备份数据目录和外部下载。随包数据位于 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。1.0.10 和 1.0.9 共用 SQLite schema 22。要回退，正常退出后启动原 1.0.9 AppImage，必要时恢复备份。

这是本地打包版本。程序身份见 `manifest.json`，运行时对应源码见 `appimage-runtime-sources-1.0.10.tar.gz`。
