# animewallpapers 1.0.5 Linux x86_64 AppImage

1.0.5包含界面与账号评分体验优化、Konachan验证恢复、较大原图和完整下载文件名修复，以及长期使用的记录自动淘汰。使用统一Electron43.8.6、原Svelte界面和Rust业务核心；普通Release，不使用smoke或受控写回构建。

## 启动

```bash
sha256sum -c SHA256SUMS
chmod +x animewallpapers-1.0.5-x86_64.AppImage
./animewallpapers-1.0.5-x86_64.AppImage
# 无FUSE时
./animewallpapers-1.0.5-x86_64.AppImage --appimage-extract-and-run
```

适用当前Linux x86_64／CachyOS KDE。自带Electron和Node，系统动态库见`native-requirements.txt`。记住登录需要宿主可用的Secret Service和`/usr/bin/secret-tool`，钱包不可用时仅内存登录；不关闭Chromium沙箱，不支持`--no-sandbox`。

## 主要变化

- 紧凑标签收藏、跨站通用彩色标签、原地编辑和多选删除，空收藏且无查询标签时隐藏；热门日期在窄窗口换行。
- 首次按屏幕比例、约半屏面积打开，调整后的大小及最大化状态下次恢复；Wayland首次按主屏计算，位置由桌面管理器决定。
- 设置按功能分组，默认下载画质与目录管理更直接；两站详情自动读取个人评分，点击星级写回、累计点亮，3星对应源站收藏。写回绑定账号、持久排队，未知结果先只读核验。
- Konachan需要挑战时自动显示固定官网验证窗口，完成后有界核验并恢复；正常Session免弹窗，不读业务DOM，不轮询保活或自动重放未知写入。
- JPEG上限20MiB，JPEG／PNG原图100MiB；查看仍有单边16384、32Mi像素与有界解码约束。下载保留完整源站文件名，同名不覆盖。
- 图片缓存按容量和条数淘汰最久未用内容；搜索／浏览历史保留100／200条。接近容量时，下载成功记录保留最近500条、当前账号已确认评分保留200条；文件、收藏及失败／未决记录保留。取消本地收藏同步清理其专属元数据和标签。

## 数据与恢复

与1.0.4随包入口共用`${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`；源码试用仍在仓库`.tools/electron-d1/`，不自动导入。正常关闭旧版后再打开新版，切换前备份完整业务目录和外部下载；不要复制覆盖运行中的SQLite或旁文件。本轮无数据库迁移，不保证任意降级；旧1.0.4包保留，回退前关闭新版并保留当前数据及备份。

浏览器Session仅内存，两站系统钱包按站隔离并在重启后重新认证、核对稳定ID。K普通评分默认开放；只读可用`ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers-1.0.5-x86_64.AppImage`。不自动上传本地收藏。已淘汰下载记录无法从下载列表打开／核验，但文件仍在原目录。受保护任务占满容量时提示处理，不删除未决证据。

## 验证与限制

源码完整离线回归、Rust默认／全特性、fmt、严格Clippy及实际worker管道已通过；本次打包核验与精确身份见随包`manifest.json`和`SHA256SUMS`及仓库发行记录。普通Electron GUI、真实钱包重启、实际renderer进程树、CPU／PSS及真实长期资源采样没有本版新证据；旧候选反馈只保留原范围，故障专项后移，不冒记实机通过。Konachan #410447原图及部分20／100MiB实际正文边界仍待试用。

Electron与依赖许可材料随包位于`payload/materials/`，AppImage runtime匹配源码另附`appimage-runtime-sources-1.0.5.tar.gz`。应用与图标授权范围不改变，不改变私有仓库可见性；不捆绑宿主共享库。
