# 使用指南

1.0.4 已提交并发布到[现有私有仓库](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.4)。正式入口为`releases/1.0.4/animewallpapers-1.0.4-x86_64.AppImage`，本地附件与发布页一致。旧发行包、重复程序副本及缓存已清理，业务数据保留；完整身份与证据见[发行记录](validation/appimage-1.0.4-2026-11-05.json)。


当前入口为1.0.5双站普通Release；旧试用入口和启动器已删除，历史反馈见[验证索引](validation/README.md)。

## 1.0.5 AppImage（2026-11-05）

[1.0.5私有Release](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.5)已发布；本地`releases/1.0.5/animewallpapers-1.0.5-x86_64.AppImage`已取回相同字节，随包worker **804ec59d**。附件身份见[发行记录](validation/appimage-1.0.5-2026-11-05.json)。正常关闭其他版本后运行：

```bash
cd releases/1.0.5
sha256sum -c SHA256SUMS
./animewallpapers-1.0.5-x86_64.AppImage
```

无FUSE加`--appimage-extract-and-run`。与1.0.4随包入口共用原数据目录，先备份完整业务目录和外部下载；源码试用数据不自动导入。1.0.4文件保留，回退前关闭新版、保留当前数据及备份，不直接覆盖运行中的SQLite。本轮无迁移，但不承诺任意降级。新GUI、实际钱包重启与资源采样仍待验，详见[发行说明](releases/appimage-1.0.5.md)。

## 1.0.5 界面与评分优化源码普通Release（2026-11-05）

这是独立的本机源码试用入口，数据目录与上方AppImage不同。先正常关闭其他版本，从仓库根目录运行：

```bash
bash scripts/run-electron-trial.sh
```

不加 `--debug` 即使用1.0.5普通Release，worker **377ccd22**；debug为 **b68da5b3**。依赖本机现有 `/usr/lib/electron43/electron`，沿用 `.tools/electron-d1/` 的源码试用数据，不自动导入1.0.4 AppImage数据。界面历史与验证见[本轮记录](validation/ui-feedback-1.0.5-2026-11-05.json)，当前源码身份及长期维护回归见[维护记录](validation/storage-retention-2026-11-05.json)。

标签收藏直接在收藏栏管理：“管理标签”打开后，标签右上角出现编辑与删除按钮，可多选／全选后批量删除；编辑可改显示名称、调整顺序或设为主页。“我的图库”只保留本地收藏与历史。普通标签跨站合并，点击后在当前站搜索，长标签完整换行；旧组合书签保留原站点和条件。标签按已读取到的源站类别着色，未确认类别使用中性色，不逐标签补发网络请求。重点查看右侧分级／热门周期／筛选及标签收藏，设置内新增默认下载画质和双站账号入口。两站详情自动读取个人评分，随后点击星级直接写回，悬停／键盘焦点累计点亮；3星对应源站收藏，清除也会取消源站收藏，本地收藏独立。有效观测最多复用5分钟并绑定账号代次与图片；过期重新只读获取，写后仍核验，未知结果请进入同步记录只读核验，不连续重试。

追加布局调整：标签收藏改为紧凑同排，无收藏且当前搜索无标签时隐藏整个区域；热门日期按钮在窄窗口自动换行。首次打开窗口按屏幕宽高比、约一半屏幕面积初始化（1920×1080约1358×764）；调整后保存大小和最大化状态，下次打开恢复，换到较小屏幕时限制在工作区内。尺寸记录位于源码数据目录的`profile/window-state.json`，恢复副本独立保存。Wayland不支持全局鼠标坐标，首次尺寸按主屏计算，窗口实际落点由桌面管理器决定，见[Electron屏幕说明](https://www.electronjs.org/docs/latest/api/screen)；多屏／缩放和实际拖动重启仍待普通GUI确认。

切换Konachan时，业务API遇到挑战或本站仍处于挑战暂停状态会自动显示验证窗口，无需先点打开；已有可用Session正常请求不弹窗。验证后自动刷新已获上一轮用户确认，本轮继续复用：完成一次加载后自动核验固定API，通过后自动刷新并为记住账号重认证。失败保留窗口和手动恢复，最多四次新文档触发的核验，不后台轮询或绕过验证。未记住的账号在验证文档替换旧绑定后可能需要重新输入凭据。

Y #1259455已通过实际worker PNG原图查看和下载；K #410447及真实评分速度／官网验证自动恢复仍待普通GUI确认。专用JPEG上限20MiB，原图JPEG／PNG上限100MiB，查看另限单边16384、32Mi像素，解码和摘要仍校验。新下载保留源站媒体的完整文件名，不截短，无法完整保存时明确报错；旧下载路径保留，同名不覆盖。未覆盖样本不承诺所有格式可用。

关闭试用后可继续使用已发布的1.0.4 AppImage，两个入口的数据目录独立；不复制覆盖业务库，下载文件保留在各自选定的目录。本轮无数据库迁移、不改1.0.4附件。

长期使用维护：设置的图片缓存区显示自动保留策略。新建下载前总记录达到800条时，淘汰旧成功记录至最近500条；新建评分操作前当前账号达到800条（或全局达到9000条）时，淘汰该账号旧已确认记录至最近200条。自动清理不会删除图片文件、收藏、镜像、失败／待核验／未完成记录，也不处理其他账号同步记录；全部为本地维护，不产生源站写入。主动取消本地收藏时，另会一并删除本次条目的专属元数据与标签，独立历史和下载保留；旧库此前遗留的无收藏元数据不作启动全库清理。已淘汰的下载记录不再显示，仍可从原下载目录使用文件。受保护记录占满容量时需处理原任务；重新启动后待核验的下载不会直接淘汰。无需迁移数据库；尚未进行真实长期桌面运行或CPU／PSS采样，离线积累回归不能当作永久流畅保证。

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
