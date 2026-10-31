# animewallpapers 1.0.2 Linux x86_64 AppImage

本次为用户要求的本机个人正式包，使用 `releases/1.0.2/` 交付校验、审计、许可原文与匹配第三方源码。没有创建公开 GitHub Release；图标素材未附独立再分发许可，保留个人使用与私有仓库边界。真实产物身份与验证以随包 manifest 和 checks 为准。

本版增加系统安全存储记住登录、会话内返回／前进和投稿者投稿页；详情去掉切换缩略图按钮，下载常驻展开，标签块显示名称与类别并自动换行，高清正文会话内有界缓存；首次下载优先确认目录。Linux 标题图标与页眉统一使用指定的 store tile，移除站点字样；底部数字页码随滚动更新，并支持输入页码直接跳转（当前最多 1000 页，已确认末页时限制到末页）。

## 启动与数据约定

```bash
chmod +x animewallpapers-1.0.2-x86_64.AppImage
./animewallpapers-1.0.2-x86_64.AppImage
# 无 FUSE 时
./animewallpapers-1.0.2-x86_64.AppImage --appimage-extract-and-run
```

使用方式见 [使用指南](../TRIAL.md)。沿用 Ubuntu 22.04／GLIBC 2.35／GLIBCXX 3.4.30 基线和原系统桌面库要求；安全存储助手 `libsecret-tools 0.20.5-2` 随包提供，宿主需运行可用的 Secret Service。未安装或替换宿主系统软件。

正式数据与缓存目录保持不变。SQLite 结构未改变，但含新投稿者查询的数据不兼容旧版查询解析；回退须使用升级前完整备份，并保留试用后的数据。升级与回退前退出程序、备份完整数据目录。记住登录的凭据只在桌面钱包，本地数据目录的 `remember-login.enabled` 仅含账号 ID；退出账号会先停用该标记。回退旧版本前可先退出账号以清除钱包条目。账号镜像、收藏、下载文件不随退出账号删除。

本版及旧包身份保留在 [manifest](manifest.json)。验证范围与限制见 [状态](../../STATUS.md)；构建成功不等同于完整平台或真实账号验收。动态库可替换与重建步骤沿用 [AppImage 构建说明](../../scripts/appimage/README.md)，对应源码和实际配方随交付提供。
