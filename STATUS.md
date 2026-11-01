# 当前状态

更新：2026-11-01。当前正式交付为 **1.0.3 Linux x86_64 本机个人 AppImage**；开发目标为 **1.0.4 Konachan**。本页只记录当前程序、交付及验证边界，任务顺序统一见[TODO](TODO.md)。

## 正式1.0.3

- 入口：`releases/1.0.3/animewallpapers-1.0.3-x86_64.AppImage`，普通Release，不启用smoke或受控写回特性。完整版本变化见[发行说明](docs/releases/appimage-1.0.3.md)，摘要、大小、ABI与材料身份见[manifest](docs/releases/manifest.json)。
- 支持yande.re浏览、高清、下载、本地图库与可选账号；Konachan、其他平台与自动设置壁纸未在此正式包开放。
- Ubuntu22.04隔离构建基线；Ubuntu可见窗口、免FUSE及KDE Wayland/FUSE、X11/免FUSE启动有既有证据。具体范围见[发行验证](docs/validation/appimage-1.0.3-2026-10-31.json)，不外推为所有桌面／发行版或完整实体交互通过。
- 源码与发行记录按既有授权同步私有开发分支，不创建公开Release、标签或合并main；本页不代表本次未提交工作已同步。

## Konachan当前候选

保留Tauri主界面和yande.re链路，Konachan由隔离Electron原生网页角色读取同一官网会话的有限DOM，Rust继续负责解析、图片、缓存和本地业务。暂不迁移统一Electron外壳；当前优先完成Konachan功能及正式交付，架构边界见[架构](docs/ARCHITECTURE.md)。

| 内容 | 当前事实 |
| --- | --- |
| 日常试用 | **120d586b**冻结普通程序，入口`bash scripts/run-konachan-app-window-trial.sh`；程序版本号仍为1.0.3，不是正式1.0.4 AppImage |
| 已确认交互 | 搜索、翻页、详情标签、取消后立即重试、停留后继续，验证窗口按需显示、通过后收起，正常加载初始隐藏 |
| 稳定性基线 | dea579d6约5分钟完整应用采样，PSS约924–990MiB、单核CPU均值4.02%；用户接受其作为本轮基线，不再追加长期采样作为上线前置。测量时长与程序身份保持原证据范围 |
| 实现清理 | 工作源码只保留现行Electron路线；旧WebKit／调试管道实现及专属依赖已移除；修正yande.re按ID重开解析分派 |
| 搜索开发 | **0a188afa**普通Release，入口`bash scripts/run-konachan-calendar-trial.sh`；包含宽高／比例／分数／日期／投稿者筛选、排序及日／周／月／年评分排行。前端／工具18组、Rust默认767／全特性807项（各14忽略）、fmt、严格Clippy、普通Release通过。本轮真实读取首项日期查询因`challenge`暂停，未取得结果，新程序GUI尚未验收；未切换120d586b日常入口 |
| 清理版验证 | 前端／工具17组，Rust默认761／全特性801项（各14忽略）、fmt、严格Clippy与普通Release构建通过；宿主／提取脚本字节与120d586b一致。**新构建未单独启动GUI，日常入口未切换** |
| 日常入口尚未开放 | 补全、高级查询／排序／排行、高清与下载、账号读取及写回；120d586b只开放有限匿名网页浏览和预览链路。开发候选新增查询与排行仍待实机／源站验收 |
| 交付限制 | 依赖本机Electron43；正式运行时分发与实际AppImage待完成，仅有本机Linux KDE／X11的相关成功反馈 |

当前用户验收见[初始隐藏记录](docs/validation/konachan-app-window-2026-11-01.json)，采样见[后台调度记录](docs/validation/konachan-background-scheduling-2026-11-01.json)，清理版身份与检查见[清理审查](docs/KONACHAN_CLEANUP_REVIEW.md)及[机器记录](docs/validation/konachan-cleanup-2026-11-01.json)。

日期／排行实现、错误分类与本地原生验证见[本轮记录](docs/validation/konachan-calendar-2026-11-01.json)；原搜索候选ced49767及其未验范围保留于[上一轮记录](docs/validation/konachan-search-2026-11-01.json)。

0591f45d、61db3d7f、dea579d6与120d586b成功程序及源码检查点保留；启动、数据与回退见[使用指南](docs/TRIAL.md#konachan-工作区候选)。旧WebKit／CDP实验只作追溯，不作为当前可选后端。历史过程原文见[整理前状态](docs/history/2026-11-01/STATUS.before-konachan-priorities.md.txt)，各次通过／失败不改写。

## 数据与限制

正式数据沿用应用标识及XDG目录；Konachan试用目录独立，不自动导入正式数据。升级前正常退出并备份完整数据及外部下载；迁移020后回退1.0.2须恢复升级前备份并保留新增数据，见[恢复指南](docs/UPGRADE_RECOVERY.md)。

自然故障随反馈定向修复；实际包、账号和新增能力按各自契约验收，不用匿名通行替代。旧版钱包、真实图片／实体输入、GNOME及其他发行版未验边界集中保留在[TODO](TODO.md#已知限制与后续反馈)，不因本轮接受5分钟采样而记为实测通过。图标素材继续限本机个人使用与私有仓库范围。
