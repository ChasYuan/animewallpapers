# 当前状态

1.0.4 已提交并发布到[现有私有仓库](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.4)。正式入口为`releases/1.0.4/animewallpapers-1.0.4-x86_64.AppImage`，本地附件与发布页一致。旧发行包、重复程序副本及缓存已清理，业务数据保留；完整身份与证据见[发行记录](docs/validation/appimage-1.0.4-2026-11-05.json)。


更新：2026-11-05。当前交付为 **1.0.4 Linux x86_64 双站 AppImage**，发行分支`codex/1.0.4`。源码已提交并同步私有仓库；按用户要求清理旧发行包、重复候选与可重建缓存，业务数据保留。

后续源码清理位于`codex/retired-tools-cleanup`，按用户追加授权提交并同步该分支，未创建新版本；已删除旧工具、无消费者资产、glib补丁树和前端退役测量桥。当前源码布局各261项，18组离线及实际worker／目录打包检查通过，worker身份保持原值；已发布1.0.4附件不变。细节见[清理记录](docs/validation/retired-tools-cleanup-2026-11-05.json)。

## 当前程序

- 已发布AppImage：124,029,432字节，SHA-256 `81fbe7897306a8bf1f5dab37d7077f7a8cb0de458932feb74a82bf6c2f335fa4`；随包worker **1bdbd1f0**，15,459,072字节，完整摘要见随包manifest。Ubuntu CI与本机构建分开登记。源码普通Release仍为 **f25043be**、debug为 **8d6fc87f**，各261项当前源码布局，版本统一1.0.4。
- AppImage入口：`releases/1.0.4/animewallpapers-1.0.4-x86_64.AppImage`；包含锁定Electron43.8.6，无需全局Electron／Node。提取后146项文件校验、布局与实际worker身份通过。依赖见`native-requirements.txt`，不沿用旧AppImage的Ubuntu验证。本地交付已替换为实际发布附件；本机预检包仅留文本身份，不按版本号混用。
- 源码入口仍为`bash scripts/run-electron-trial.sh`，debug加`--debug`。源码数据仍在`.tools/electron-d1/`；随包数据在`${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。不自动导入正式1.0.3或源码试用数据。
- 两种入口默认开放K普通评分审阅／确认；AppImage只读用`ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers-1.0.4-x86_64.AppImage`，源码用`--konachan-read-only`。不扩大真实测试账号／动作授权，不自动提交或重放旧队列。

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
- 发布CI完整检查通过：Rust默认785／全特性784，各17忽略、0过滤；fmt／严格Clippy、完整离线19组及普通Release实际worker185项JavaScript＋7项Python通过。9个发布附件大小／SHA均核对，本地已取回相同字节并复验146项payload、布局与实际worker。
- 用户已将故障恢复专项后移至正式使用后的反馈，不作为本轮代码／出包前置。现有取消、撤权、未知结果先只读核验、文件事务与数据保护保留；未测项目不冒记通过，见[TODO](TODO.md)。
- 许可证已按当前锁重建：Rust143条／npm73条；2条既有已安装缺独立原文、25条未安装包仅锁证据保留。rolldown通过项目缓存离线验签；Electron许可随包，应用／图标仅沿用本机私有使用范围。

本轮未操作真实账号、未新增源站请求／真实写入、未搬移业务数据。已按用户授权提交并同步源码，发布与清理结果见本页发行记录；没有合并main或改变仓库可见性。源码检查点及实际经过见[维护日志](docs/DEVELOPMENT_LOG.md)。
