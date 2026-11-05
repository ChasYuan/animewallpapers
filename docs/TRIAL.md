# 使用指南

1.0.4 已提交并发布到[现有私有仓库](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.4)。正式入口为`releases/1.0.4/animewallpapers-1.0.4-x86_64.AppImage`，本地附件与发布页一致。旧发行包、重复程序副本及缓存已清理，业务数据保留；完整身份与证据见[发行记录](validation/appimage-1.0.4-2026-11-05.json)。


当前入口为1.0.4双站普通Release；旧试用入口和启动器已删除，历史反馈见[验证索引](validation/README.md)。

## 1.0.4 双站普通Release（2026-11-05）

适用当前 CachyOS／KDE／Linux x86_64，自带 Electron43.8.6。正式交付为 AppImage，身份以随包 `manifest.json`、`SHA256SUMS` 和私有发布页为准；无需全局 Electron／Node，动态依赖见 `native-requirements.txt`。

先正常关闭其他版本，再从项目根启动：

```bash
cd releases/1.0.4
sha256sum -c SHA256SUMS
chmod +x animewallpapers-1.0.4-x86_64.AppImage
./animewallpapers-1.0.4-x86_64.AppImage
```

无 FUSE 时加 `--appimage-extract-and-run`。只读运行可用 `ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers-1.0.4-x86_64.AppImage`。普通评分仍须每图审阅和输入图片 ID 确认；未知结果先只读核验。K 遇挑战时由用户在官网验证窗口处理，再显式恢复／重试，不自动换路。

数据在 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，`data/` 为业务库／缓存，`profile/` 和 `recovery-ui/` 由 Electron 使用。源码启动器仍用 `.tools/electron-d1/`；旧正式包使用原 XDG 应用目录。新包不自动导入其他目录，本地收藏与源站收藏独立，浏览器 Session 仅内存，记住凭据交系统钱包。

按用户要求已删除旧 AppImage 和重复候选，不再承诺旧二进制回退；历史源码与文本证据保留。切换共享数据版本前备份完整业务目录和外部下载，不覆盖旧正式库。本轮仅在临时合成库核验旧 Electron worker1a466aa1 与新 worker 往返，不保证正式旧包原地升级或任意降级。

源码入口仍为 `bash scripts/run-electron-trial.sh`，debug 加 `--debug`。新包提取、摘要与实际 worker 管道已验；新普通 GUI、真实钱包重启、实际沙箱／进程和 CPU／PSS 未验，故障恢复专项后移至正式使用反馈。当前事实见[发行记录](validation/appimage-1.0.4-2026-11-05.json)。旧操作记录通过Git历史及验证索引追溯，不再将已清理程序作为可运行入口。
