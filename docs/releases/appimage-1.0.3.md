# animewallpapers 1.0.3 Linux x86_64 AppImage

本版为本机个人使用的普通 Release，交付目录为 `releases/1.0.3/`，不启用 smoke 或受控写回特性。不创建公开 GitHub Release；图标素材沿用个人使用与私有仓库边界。产物身份和实际验收以随包 manifest、checks 及[验证记录](../validation/appimage-1.0.3-2026-10-31.json)为准。

## 本版变化

- 简化登录入口，登录成功自动关闭；修正退出、迟到请求及钱包等待期间的会话撤销和凭证清理。
- 紧凑导航与筛选浮层、UWP 磁贴风格、自动收起的图库菜单，以及可编辑的“灵感书签”；热门与最新统一分级控件位置。
- 预览组件随布局稳定复用，修正缩放与取消生命周期；高清等待有上限，旧请求不能覆盖新图片。
- 预览与高清共享磁盘缓存，默认 5 GiB，可设 1–100 GiB；修正配额统计与替换淘汰，损坏缓存按受控流程重新获取。
- 按站点隔离账号与持久登录状态，统一站点／平台能力和资源边界；Konachan 与 macOS 仍未开放。双站验证登录只归档为后续版本设计。

## 启动与校验

```bash
sha256sum -c SHA256SUMS
chmod +x animewallpapers-1.0.3-x86_64.AppImage
./animewallpapers-1.0.3-x86_64.AppImage
# 无 FUSE 时
./animewallpapers-1.0.3-x86_64.AppImage --appimage-extract-and-run
```

沿用隔离 Ubuntu 22.04、GLIBC 2.35／GLIBCXX 3.4.30、GTK 3.24.52（关闭 Tracker）基线和标准桌面库要求；随包提供安全存储助手，宿主需有可用的 Secret Service。构建不安装或替换宿主系统库。第三方许可与匹配源码随包提供，重建方式见 [AppImage 构建说明](../../scripts/appimage/README.md)。

## 数据与回退

正式数据目录仍为 `~/.local/share/io.github.ChasYuan.animewallpaper/`，缓存为 `~/.cache/io.github.ChasYuan.animewallpaper/`，遵循 XDG 设置。仓库试用数据不自动导入，凭证只保存在系统钱包或内存。

升级前退出程序，备份完整数据目录及外部下载，保留 1.0.2 旧包。迁移 020 将业务库升级至版本 20，并为图片缓存设置添加默认值；新程序保留旧收藏、历史与设置。回退 1.0.2 必须恢复升级前完整备份，不能让旧程序直接操作升级后的数据库；另存升级后新增的数据。新版钱包凭证采用带站点的 v2 格式，旧版回退需重新登录，详见[升级恢复说明](../UPGRADE_RECOVERY.md)。

## 验证边界

构建、离线测试、合成原生交互与实际 AppImage 启动分别记录，不互相替代。真实账号重启／钱包锁定与拒绝、真实源站图片长程滚动与缩放、完整实体输入／输入法、下载／系统打开／恢复窗口交互、GNOME 与其他发行版仍有待验范围，见 [TODO](../../TODO.md)。本版结项不将这些事项记为通过，也不开放 Konachan、macOS 或壁纸功能。
