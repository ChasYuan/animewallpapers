# animewallpapers 1.0.4 Linux x86_64 AppImage

双站API普通Release：Electron承载原Svelte界面，Rust负责账号许可、SQLite、图片和下载。yande.re使用Rust API，Konachan使用同Session受限API；旧Tauri外壳和业务HTML／DOM解析已退役。

本次按用户要求提交并发布到现有私有GitHub仓库，不改变仓库可见性或应用／图标授权，不使用smoke或受控写回构建。产物以随包`manifest.json`和`SHA256SUMS`为准。

## 启动

```bash
sha256sum -c SHA256SUMS
chmod +x animewallpapers-1.0.4-x86_64.AppImage
./animewallpapers-1.0.4-x86_64.AppImage
# 无FUSE时
./animewallpapers-1.0.4-x86_64.AppImage --appimage-extract-and-run
```

适用Linux x86_64，优先当前CachyOS／KDE。自带Electron43.8.6，无需全局Electron或Node；系统动态库要求见`native-requirements.txt`，不沿用旧Tauri AppImage的Ubuntu22.04验证。记住登录需要宿主已有可用Secret Service及`/usr/bin/secret-tool`；不可用时明确使用内存模式，不作明文回退。保留Chromium沙箱，不支持`--no-sandbox`。

## 数据与操作

数据在`${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，沿用当前Electron独立候选命名空间；不自动导入旧正式1.0.3或`.tools/electron-d1/`源码数据。退出并备份完整业务目录及外部下载后再切换版本。清缓存不删除业务数据。

两站可选系统钱包重认证并核对稳定ID；正常关闭与退出账号分离。K普通评分默认开放，每次仍须审阅并输入图片ID确认；只读用`ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers-1.0.4-x86_64.AppImage`。挑战由用户在固定官网窗口处理后显式恢复，不回退DOM；写入结果未知时先只读核验，不重复提交。

## 验证与限制

已完成离线回归、严格Clippy、实际worker管道以及AppImage提取、逐文件摘要、布局与实际worker身份检查。新包GUI、实际renderer沙箱／进程树、真实钱包重启和CPU／PSS未新增证据；旧候选真实反馈保留原范围。故障恢复专项按用户决定后移至实际使用反馈，不冒记为已验。

本轮无新增数据库迁移。临时库已完成旧Electron worker1a466aa1与1.0.4往返，不代表旧正式AppImage原地升级或任意降级。按用户要求清理过往本地发行包后，不再承诺旧二进制回退；历史源码、记录与用户数据保留。

Electron及当前依赖许可材料位于AppImage的`payload/materials/`，Electron原声明随运行时保留。官方AppImage runtime及重建源档案单独提供`appimage-runtime-sources-1.0.4.tar.gz`，其中源版本和摘要按锁绑定；系统动态库没有从宿主复制进包。未增加签名或公开发行范围。
