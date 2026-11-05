# 当前状态

当前交付动作：按用户2026-11-05明确要求，1.0.4已增加AppImage封装并通过本地提取／摘要／实际worker检查，正在提交及发布到现有私有GitHub仓库。正式入口为`releases/1.0.4/animewallpapers-1.0.4-x86_64.AppImage`；最终附件身份以发布页和随包manifest为准。过往本地release／程序副本与构建缓存将清理，用户数据和历史文本证据保留。当前状态见[发行记录](docs/validation/appimage-1.0.4-2026-11-05.json)。


更新：2026-11-05。当前本机交付为 **1.0.4 Linux x86_64 双站普通Release目录**，开发分支`codex/1.0.4`。旧正式 **1.0.3 AppImage**及冻结候选独立保留，没有公开发布或替换旧包。

## 当前程序

- 普通Release worker：**f25043be**，完整SHA-256 `f25043be483d71de0117684bf6463c37fa3289406f593640b08e572f71668319`，15,634,696字节。debug为**8d6fc87f**；两种完整布局各276项，版本统一1.0.4。
- 随包目录：`.tools/desktop-packages/animewallpapers-1.0.4-linux-x86_64/`，入口`./animewallpapers`；包含锁定Electron43.8.6，无需全局Electron／Node。146项文件校验和、布局与实际worker身份通过。依赖本机系统动态库，详见包内`native-requirements.txt`，不沿用旧AppImage的Ubuntu基线。
- 源码入口仍为`bash scripts/run-electron-trial.sh`，debug加`--debug`。源码数据仍在`.tools/electron-d1/`；随包数据在`${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。不自动导入正式1.0.3或源码试用数据。
- 两种入口默认开放K普通评分审阅／确认；随包只读用`ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers`，源码用`--konachan-read-only`。不扩大真实测试账号／动作授权，不自动提交或重放旧队列。

操作、数据与回退见[使用指南](docs/TRIAL.md#104-双站普通release2026-11-05)，完整证据见[本轮记录](docs/validation/desktop-api-runtime-retirement-2026-11-05.json)。

## 实现与已有真实反馈

| 范围 | 当前事实 |
| --- | --- |
| 统一架构 | Electron＋原Svelte＋Rust业务／SQLite；旧Tauri注册／外壳、Rust非API网页协调／DOM解析和专属smoke入口已删除。Cargo默认／全特性均无Tauri／WebKit／GTK／dom_query；前端无Tauri API／CLI。Electron自身仍依赖系统GTK／GLib等桌面库 |
| 双站浏览 | Y固定Rust API；K固定同Session受限隔离API，含列表、详情／重开、补全、标签类型与公开投稿者。普通业务不读HTML／DOM；验证窗口、按站Session及固定退出清理保留 |
| 账号与写回 | 双站系统钱包重认证、稳定ID核对、退出撤权、共享镜像／持久队列保留。Y基本记住登录、指定单图1→2→3→0及K钱包正常重开／退出不恢复、普通GUI单图0→3→0已有各自旧候选反馈，不能标为本轮新产物GUI通过 |
| 图片与本地能力 | 复用原图库、历史、书签主页、设置、图片／下载、导入导出、快照及恢复。此前Y下载／正常重开／系统打开／本地收藏导入导出，以及K有限JPEG／原图样本已有反馈；原范围保留 |
| 数据兼容 | 本轮无新增数据库迁移。临时合成库在旧Electron worker **1a466aa1→1.0.4→1a466aa1→1.0.4**间保留收藏、两类历史、书签主页和设置；不是正式AppImage原地升级或任意降级保证 |

各候选真实反馈与契约的完整来源保留在[上一轮状态原文](docs/history/2026-11-05-retirement/STATUS.before-retirement.md.txt)、[K普通写回](docs/validation/konachan-product-vote-2026-11-05.json)、[K钱包](docs/validation/account-konachan-wallet-2026-11-05.json)、[高级查询](docs/validation/konachan-advanced-query-contract-2026-11-05.json)与[Y恢复](docs/validation/desktop-yandere-recovery-trial-2026-11-04.json)。旧身份不混用。

## 实际验证与限制

- 完整离线19组通过，前端类型0错误／0警告；实际默认debug与普通Release各185项桌面JavaScript、7项Python通过，0跳过；受控实际worker合成2项通过。Rust默认779／全特性778项通过，各17忽略、6项既有回环端口沙箱过滤；fmt与严格Clippy通过。退役专属测试随旧实现删除，现行API／安全／资源／存储检查保留。
- 新包146项校验和、锁定运行时／加密fuse、实际worker身份和无缺失动态库通过。一次布局约11.8ms、无GUI worker身份及停止约17.8ms，仅限该离线探测，不代表首屏／收藏或CPU／PSS。
- 当前工具无法访问桌面会话；直接Electron运行时检查因沙箱`shutdown EPERM`终止，未禁用沙箱或重复请求。新产物普通GUI、实际renderer沙箱／进程树、真实钱包重启和CPU／PSS仍未新增证据，不能用旧反馈替代。
- 用户已将故障恢复专项后移至正式使用后的反馈，不作为本轮代码／出包前置。现有取消、撤权、未知结果先只读核验、文件事务与数据保护保留；未测项目不冒记通过，见[TODO](TODO.md)。
- 许可证已按当前锁重建：Rust143条／npm73条；2条既有已安装缺独立原文、25条未安装包仅锁证据保留。rolldown通过项目缓存离线验签；Electron许可随包，应用／图标仅沿用本机私有使用范围。

本轮未操作真实账号、未新增源站请求／真实写入、未搬移业务数据，未暂存、提交、推送、合并、打标签或公开发布。源码检查点及实际经过见[维护日志](docs/DEVELOPMENT_LOG.md)。
