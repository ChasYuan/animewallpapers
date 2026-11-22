# 当前状态

## 1.0.13 正式发行（2026-11-22）

[v1.0.13](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.13) 已发布为私有仓库的 Latest。标签指向 `f428a32`，源码树与开发分支的发行提交一致。Linux CI 和[发行工作流](https://github.com/ChasYuan/animewallpaper/actions/runs/45022237497) 均通过。

已从正式工作流取回 9 个附件，逐一核对 GitHub Release 的大小与 SHA-256。AppImage 为 124,418,552 字节，SHA-256 为 `acfefd09abbc80072cef24eb2419421a0ac8f286d5a1f38f6f4fb687fec5ac0e`，随包 worker 为 **2011d22b**。已核对正式包内的源码输入、文件清单和实际 worker 身份，并在 CachyOS／Wayland 的独立数据目录以免 FUSE 方式两次启动、正常关窗。本次环境限制 FUSE 挂载，正式包的真实账号重启与 4K 高刷新率体验待日常试用。详见[发行记录](docs/validation/appimage-1.0.13-2026-11-22.json)和[使用指南](docs/TRIAL.md)。

## 1.0.13 本机界面试用（2026-11-22）

`codex/1.0.13` 从 `3200543` 建立。普通源码 Release 已恢复拟物光影，标签页入口改为「我的标签」。发行前修复了输入法确认误提交、筛选弹层的浏览快捷键冲突和收藏详情裁切。使用 Electron 43.8.9，前端为 `index-BEv148A9.js` 和 `index-CrhJY7Io.css`，worker 为 **79700d9f**，269 项构建清单已核验。

在本机 Umbriel／Wayland 的独立目录已验证普通窗口可见、worker 就绪及正常关窗。深浅主题、窄窗和键盘交互使用本地合成数据在 Electron 中核对。4K／高刷新率的本版主观手感待试用。详见[维护日志](docs/DEVELOPMENT_LOG.md)和[启动与回退](docs/TRIAL.md)。

## 1.0.12 正式发行（2026-11-18）

[v1.0.12](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.12) 已发布为私有仓库的 Latest。标签指向 `361ec73`，与本地发行提交 `69514d9` 源码树一致。两个分支的 Linux CI 和[发行 CI](https://github.com/ChasYuan/animewallpaper/actions/runs/44223689172) 均通过，包括从 1.0.11 正式 worker 生成数据再升级到 1.0.12 的回归。

正式包为 124,414,456 字节，SHA-256 为 `2aa92d98ac9c39a361b172473818e56ddd6fb121e9667567931f1baafa52f3fa`，随包 worker 为 **8256c30d**。本机 `releases/1.0.12/` 已保存全部 9 个附件，并按远端大小与摘要复核。在本机 Umbriel／Wayland 用独立数据目录两次启动该正式 AppImage，均确认普通窗口可见、worker 就绪、合成器关窗后正常退出。此前用户确认的账号验收属于下方源码试用记录。启动见[试用指南](docs/TRIAL.md)，文件身份和核验范围见[发行记录](docs/validation/appimage-1.0.12-2026-11-18.json)。

## 1.0.12 本机源码试用（2026-11-18）

本地分支 `codex/1.0.12` 从 `30761a1` 建立。普通源码 Release 使用本机 Electron 43.8.9，前端入口为 `index-DxLAxWvt.js`，worker 为 **026aa169**，269 项启动清单通过。试用入口见[试用指南](docs/TRIAL.md)。

本机 Umbriel／Wayland 的普通窗口开关与重开、真实钱包合成条目往返已实测。随后，用户确认双站真实账号恢复、4K／约 160 Hz 图库滚动及此前列出的日常试用事项均已验证完成。验收范围见[维护日志](docs/DEVELOPMENT_LOG.md)，启动耗时和资源采样见[本机审查记录](docs/validation/performance-login-1.0.12-2026-11-18.md)。

## 1.0.11 重发构建完成／发布受阻（2026-11-11）

源码已同步 `codex/1.0.11` 与 `main`，提交 `47882ef` 与本地 `768a940` 源码树一致。两分支CI全部通过，发行CI的完整离线、Rust、升级回归与AppImage构建校验通过；仅发布步骤创建旧版归档标签时被GitHub拒绝（HTTP403）。用户暂时无法代建标签，现有v1.0.11标签与9项旧附件未变，不能将本轮记为已发布。

CI新包已取回 `.tools/appimage-build/1.0.11-republish-ci/animewallpapers-1.0.11-x86_64.AppImage`，124,402,168字节，SHA-256 `0ed731069771fc86bf3969caded68603bbefabe76c5def097ab98e08d0bd1f40`，随包worker **06cb6a55**。压缩包、附件摘要、155项payload、应用源码与实际worker身份复验通过。11 月 18 日按用户确认关闭重发跟进项。仓库保存的最后一份[发行回执](docs/validation/appimage-1.0.11-republish-2026-11-11.json)记录了上述 403，启动见[试用指南](docs/TRIAL.md)。

## 1.0.11 新拟物层级优化试用（2026-11-11）

已按用户要求构建普通Release与本地AppImage，包含详情／标签／下载行材质减重、设置选中态、下拉选项与文字可读性优化，保留此前图库按钮与分级徽标修正。包位于 `.tools/appimage-build/1.0.11-material-polish/animewallpapers-1.0.11-x86_64.AppImage`，124,504,568字节，SHA-256 `1eb0a0d3b60a83bf9cd9e8fa3f5813c5db4c598b428b3a39ad9fab6eb8cdc2be`。随包Electron43.8.6，worker **8921f622**；包内文件、启动布局、实际worker身份与8项交付文件摘要核验通过。前端类型检查及四组相关回归通过，普通GUI视觉待验。用户正常关闭旧版后已启动新包，确认主进程、renderer与worker存活；未做视觉验收。源码快照 `.tools/snapshots/2026-11-11-1.0.11-material-polish/`。入口、数据与回退见[试用指南](docs/TRIAL.md)。旧包保留，未发布。

## 1.0.11 详情分级修正试用（2026-11-11）

按用户要求重新构建普通Release及本地AppImage，包含等宽中文分级徽标与此前“我的图库”按钮修正。包位于 `.tools/appimage-build/1.0.11-detail-rating/animewallpapers-1.0.11-x86_64.AppImage`，124,504,568字节，SHA-256 `5fa39bc432377025a705953ca64206d96c01aa95de6fc4d106befb9a96f89daa`。随包Electron43.8.6，worker **8921f622**；155项payload、启动布局、实际worker身份及8项交付文件摘要通过。类型检查与详情回归复用本次源码已通过结果，普通GUI视觉未验。源码快照 `.tools/snapshots/2026-11-11-1.0.11-detail-rating/`；启动、数据与回退见[试用指南](docs/TRIAL.md)。未覆盖旧包、未发布。

## 1.0.11 我的图库按钮修正试用（2026-11-10）

用户截图反馈主界面“我的图库”按钮与相邻入口形状不一致。按钮移入收藏入口组后丢失原父容器提供的样式，现复用 `home-entry` 胶囊、尺寸和图文排列。类型检查及发现回归通过，普通Release和本地AppImage已重建并核验。试用包 `.tools/appimage-build/1.0.11-library-button/animewallpapers-1.0.11-x86_64.AppImage`，SHA-256 `17b9f6eddcb2773a6628a967dfeb6d49ad0e097268cc4805e6e3dbabd0466a10`，worker **8921f622**。使用既有AppImage数据目录，关闭后可回退下方正式包；此次按钮视觉待用户确认。快照 `.tools/snapshots/2026-11-10-1.0.11-library-button/`。

## 1.0.11 正式发行（2026-11-10）

已发布 [v1.0.11](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.11)，发行提交 `4db3c55e2ea09418949977622cc8988ab30cc80a`，与本地 `ffb3c1a` 源码树一致。主线、分支和[发行 CI](https://github.com/ChasYuan/animewallpaper/actions/runs/42830872290)全部通过，包含完整离线、Rust fmt／严格Clippy／默认及全特性测试、1.0.10合成升级和AppImage校验。

本地 `releases/1.0.11/` 已取回9项正式附件并逐项核对大小与SHA-256。AppImage为124,402,168字节，SHA-256 `49e1e0415ec8f1e80822d1382e1db53128ccf688e1ad19a2ecb19c2f0c23f970`，随包worker **06cb6a55**（16,742,464字节）。155项payload校验、27项随包布局、264项源码输入和实际worker身份均通过。CI重建许可材料，清单记工作树有改动，源码输入逐项一致。

首次发行因旧npm来源回执绑定旧锁文件而停止；重新验证来源与发布签名并归档1.0.11回执后，完整重跑通过。普通GUI、真实钱包、评分补交和资源表现仍保留未验边界。启动与回退见[试用指南](docs/TRIAL.md)，完整证据见[发行记录](docs/validation/appimage-1.0.11-2026-11-10.json)。

## 1.0.11 深色材质一致性修订（2026-11-10）

同步系统／手动深色的悬停和选中色，标签类别与分级徽标采用深浅双配色，标题栏沿用深色实色材质，设置开关补齐凹槽与滑块阴影，修正搜索补全阴影被覆盖。前端 `index-Co8ziohk.js` / `index-CwMjT1BB.css`，worker **8921f622**。18组离线回归通过，最终样式另经类型检查；13组深色文字／实色背景配对计算对比度均超过4.5。实际GUI、混色背景与禁用态视觉仍待实机确认。

## 1.0.11 跨页面材质补齐（2026-11-10）

补齐搜索补全、折叠入口、普通复选／单选、收藏选中态、下载设置／详情／清理审阅、账号与恢复面板的新拟物材质，浅色弹层统一使用双向面板阴影。类型检查零错误／零警告、18组离线回归及普通Release构建通过。前端 `index-Q9SVoteu.js` / `index-BtI3iM0o.css`，worker **8921f622**。实机视觉与高对比度呈现仍待试用。

## 1.0.11 控件与详情交互修订（2026-11-10）

详情改为非模态内容层，使标题栏设置、下载等入口可用，补齐 Escape 关闭与初始焦点。返回按钮仅保留图标；搜索、下拉选择及其选项、详情标签和面板加强统一新拟物效果。普通 Release 前端为 `index-jwQ5dpMr.js` / `index-Xiy5PgND.css`，worker **8921f622**。类型检查零错误／零警告，详情回归通过；实际 KDE 窗口交互与视觉仍待试用。启动命令沿用 `bash scripts/run-electron-trial.sh`。

## 1.0.11 源码试用启动恢复（2026-11-10）

启动报 `desktop_build_changed`：旧构建清单中的 7 个源码摘要与工作树不一致。已用现有项目工具链完整重建普通 Release。前端为 `index-DiluEWcf.js` / `index-kBQxqYSD.css`，worker 为 **8921f622**（16,916,496 字节）。本机 Electron 43.8.7 的启动布局校验通过全部 269 项，使用新 Release worker 的 `test:desktop` 通过。源码快照在 `.tools/snapshots/2026-11-10-1.0.11-trial-startup/`。本次未打开普通窗口，GUI 验收仍待试用。启动及重建命令见[试用指南](docs/TRIAL.md)。

## 1.0.11 UI 升级源码试用（2026-11-09）

追加布局细化后当前前端为 `index-CKalDkh4.js` / `index-kBQxqYSD.css`；worker仍为 **44e945c3**，269项启动清单。用户确认详情右栏约25%，现采用75:25；标准图库横向卡片、单行尺寸／总分／分级，设置行列对齐及详情工具分组进一步按14–17修正。类型检查、前端13组＋工具5组离线回归和普通Release构建通过。快照 `.tools/snapshots/2026-11-09-1.0.11-layout-refined/`。普通GUI视觉对照仍未完成，不能声称严格像素还原；以下身份为前序历史。

同日按综合稿14–17追加结构调整：主界面入口重新分组、页码居中；详情采用约68:32主辅分区及横向下载行；设置改居中双栏与主题／密度分段按钮；下载改宽弹窗、独立状态列和底部清理入口。当前前端 `index-CJ2vuuxr.js` / `index-DlMAUAG7.css`，worker仍为 **44e945c3**。类型0错误／0警告、18组离线检查、Release构建及269项启动清单通过。源码快照 `.tools/snapshots/2026-11-09-1.0.11-layout/`；普通GUI及逐页视觉验收仍未完成。下文保留此前构建历史。

同日深色材质修订已更新普通源码Release：前端 `index-D_0ebI_p.js`，worker仍为 **44e945c3**，269项启动清单校验通过。深色采用较明亮的石墨蓝同色底板、弱描边、统一凸起／悬停／凹陷阴影；深色弹层采用实色材质，浅色局部透明偏好保留。18组离线检查通过，实际深色GUI效果待试用。新增快照 `.tools/snapshots/2026-11-09-1.0.11-dark-material/`；下文保留首轮构建身份及验证范围。

按用户确认的当前综合稿接入浅蓝／深色新拟物控件、搜索旁收藏星形按钮、双站选择组和随机入口。详情铺满内容区域，查看工具与页内计数在顶部，底部标签固定占位并内部滚动，下载版本常显；↓复用S三星动作。保留现有翻图慢写入、账号与下载恢复保护，数据库仍为schema 22。

普通源码Release已构建，前端 `index-Bd4m44GG.js`，worker **44e945c3**（15,805,712字节），269项启动布局校验通过。源码检查点 `.tools/snapshots/2026-11-09-1.0.11-ui-trial/`；完整18组离线回归、类型0错误／0警告、Rust fmt／严格Clippy通过。Rust默认793／全特性792项通过，各17项既有忽略、6项回环监听受限过滤；实际1.0.11 Release worker管道198项JavaScript＋7项Python通过。Rust全套在版本字段升级前运行，Rust业务源码未变；新版本worker另经构建、身份和管道核验。

**本轮没有GUI验收证据。** 本地预览监听因沙箱EPERM停止，静态文件预览被浏览器URL策略拒绝；未绕过。布局、深浅／窄矮／高DPI、焦点、标签动态稳定性、短时资源及真实源站操作仍待实机，不将截图草稿或离线编译视为通过。未提交、推送、打AppImage或发布，正式发行仍为下方1.0.10。启动、数据和回退见[试用指南](docs/TRIAL.md#1011-ui-升级源码试用2026-11-09)。

## 1.0.10 正式发行（2026-11-09）

已发布 [v1.0.10](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.10)，发行提交 `d09b76877fdca6daf2cdb871c62f25b72d8d2631`。[发行 CI](https://github.com/ChasYuan/animewallpaper/actions/runs/42621815505) 全部成功，包含完整离线检查、Rust fmt／严格 Clippy／默认及全特性测试、1.0.9 升级回归和 AppImage 校验。9 个正式附件上传后逐项核对大小和摘要，再解除草稿状态。正式 AppImage 为 124,078,584 字节，SHA-256 `6e961093a1793ed45e2f42ce09c4373108306f38b1001b212c3c8c2a515c0250`。本轮通过 GitHub API 复核发布状态及附件元数据，未下载正式附件到本机；本地 `.tools/appimage-build/1.0.10-final/` 为不同构建身份，不能混用摘要。长时间偶发卡顿、普通 GUI、钱包及评分补交仍保留原未验边界。

## 翻图响应源码试用（2026-11-09）

同日追加缩略图分级短文案：安全／可疑／露骨／未知，悬停和读屏保留完整分级。源码普通 Release 已更新为前端 `index-Dm6m42de.js`，worker 不变，269 项启动布局校验通过；本次类型检查和 7 项网格测试通过，未新增普通 GUI 验收。追加快照 `.tools/snapshots/2026-11-09-thumbnail-rating-short/`。下段保留追加前的身份与完整回归范围。

1.0.10 普通 Release 源码试用已重建，历史慢写入不再阻塞翻图，积压按键与长按受限。18 组离线检查通过，普通 Electron／KDE 长时间卡顿仍待复验。前端入口 `index-Dw5gNJm0.js`，worker **8f7fc505**，269 项构建清单。源码检查点为 `.tools/snapshots/2026-11-09-viewer-navigation-review/`，启动、数据与回退见[试用指南](docs/TRIAL.md#翻图响应源码试用2026-11-09)。现有 AppImage 未重打包，以下旧包不包含本次修复。

## 1.0.10 颜色呼吸 AppImage 试用（2026-11-08）

Linux x86_64 普通试用包在 `.tools/appimage-build/1.0.10-status-tone-trial/`。AppImage 为 124,172,792 字节，SHA-256 为 `745a8ff6a8aa352b4270e629322f03461db7fe277c490122416df8d44c7b97e1`。已核对交付文件摘要、154 项包内文件、启动布局及随包 worker **8f7fc505**。构建以 `acface1` 为基线，包含未提交的界面改动，快照位于 `.tools/snapshots/2026-11-08-ui-status-tone-appimage-trial/`。普通 AppImage 窗口待实测。启动和回退见[试用指南](docs/TRIAL.md#1010-颜色呼吸-appimage-试用2026-11-08)。

## 界面状态呼吸动效源码试用（2026-11-08）

1.0.10 本地普通 Release 已重建。主界面刷新、详情画质和翻页、评分及其他操作在原控件上通过背景色呼吸提示等待。下载、收藏、账号、历史和设置的独立状态通过低对比色带显示，完成、暂停和异常使用静态色。开启减少动态效果时，等待用固定色调表示。悬停和读屏可读取状态，下载保留字节数及已知进度。

18 组离线检查、状态组件渲染检查与 269 项启动布局校验通过。前端入口为 `index-Dyo3qMm3.js`，worker 为 **8f7fc505**。源码快照位于 `.tools/snapshots/2026-11-08-ui-status-tone-trial/`。普通 Electron／KDE 视觉效果待实测。启动与数据位置见[试用指南](docs/TRIAL.md#界面状态呼吸动效源码试用2026-11-08)。

## 1.0.10 本地 AppImage（2026-11-08）

Linux x86_64 AppImage 已在本地打包，使用干净源码提交 `8db9e898`，内置 Electron 43.8.6。AppImage 为 124,168,696 字节，SHA-256 为 `812e75e53dde178f050fd89a1cc3511c50e3c5fadf1e58a419b01cfb433070d4`。已核对全部交付文件摘要、154 项包内文件、启动布局和随包 worker **8f7fc505**。18 组离线检查通过，含从正式 1.0.9 worker 生成合成数据再升级的回归。源码试用评分栏已获确认，AppImage 普通窗口、真实钱包重启、评分补交及资源表现待实测。启动与回退见[试用指南](docs/TRIAL.md#1010-本地-appimage2026-11-08)。

## 1.0.10 本地源码试用（2026-11-08）

Linux x86_64 普通 Release 已构建，使用本机 Electron 43。详情评分栏只保留星级、同步和取消评分。同步读取源站，核验已有提交，且仅在原评分仍有效时补交一次。已移除同步按钮的状态角标，保留加载动效、悬停提示和读屏播报。此次类型检查、详情账号测试与启动布局校验通过。

评分同步改动此前通过 18 组离线检查、Rust fmt／严格 Clippy 及 13 项 Rust 核验测试。组件合成验证覆盖正常刷新、已生效、补交、冲突、未知、基准变化、切换账号和离开当前图。实际 worker 为 1.0.10，摘要 **8f7fc505**，15,806,408 字节。源码快照位于 `.tools/snapshots/2026-11-08-1.0.10-score-no-badge-trial/`。普通 Electron／KDE 交互和真实源站补交待实测。启动、数据位置及回退见[试用指南](docs/TRIAL.md#1010-本地源码试用2026-11-08)。

## 1.0.9 当前发行（2026-11-07）

Linux x86_64 AppImage 已发布为 [v1.0.9](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.9)，发行源码为 `9f528fdc`，与本地 `6dfdecc` 的源码树一致。主线和发行 CI 均通过，发行 CI 包含从 1.0.8 worker 生成数据再升级的回归。

本地已取回并逐项校验 9 个附件，复核了 153 项包内文件、267 项构建清单与实际 worker 身份。AppImage 为 124,078,584 字节，SHA-256 为 `5428288128cc63293d9af363450681f6dba834974543f1712b993ed330b0c446`，随包 worker 摘要为 **4809b71c**。CI 重新生成了许可材料，清单记录工作树有改动，程序源码输入逐项核对一致。普通窗口、真实账号、下载和性能仍待实机。见[试用指南](docs/TRIAL.md#109-appimage2026-11-07)和[发行记录](docs/validation/appimage-1.0.9-2026-11-07.json)。

## 1.0.9 本地源码试用（2026-11-07）

Linux x86_64 普通 Release 已构建，使用本机 Electron 43。启动布局通过 267 项输入和产物校验，实际 worker 为 1.0.9，摘要 **67f8c8b0**，15,806,104 字节。源码快照位于 `.tools/snapshots/2026-11-07-1.0.9-data-compatibility/`。启动、数据位置和回退见[试用指南](docs/TRIAL.md#109-本地源码试用2026-11-07)。

详情包含逐版本下载、精简星级、稳定看图布局、紧凑标签与低优先级高清预取。完整离线检查 18 组通过，含实际 Release worker 管道。Rust fmt 和严格 Clippy 通过。默认及全特性套件分别通过 793 和 792 项，各有 17 项既有忽略及 6 项因沙箱禁止回环监听而过滤。定向测试确认前后台读取同一高清只发起一次模拟网络请求，并覆盖相邻页去重、失败后显式重试及关闭后迟到回执。

标签栏按反馈改为随行数收起，标签文字单行横向展开，整枚标签自动换行。下载区恢复单列排列并保持展开，尺寸、格式和大小可换行显示。画师、角色等详情标签使用类别色、图标和文字，一般与类型未确认的标签使用中性色。本次类型检查、详情测试和普通 Release 构建清单校验通过。普通 Electron／KDE 布局、真实逐版本下载、源站评分和翻图耗时、CPU、内存仍待实机验收。数据库仍为 schema 22。

数据兼容核对使用正式 1.0.4 至 1.0.8 worker 逐版生成独立合成库，1.0.9 均可打开、保存并重启。1.0.4／1.0.5 从 schema 21 迁移到 22，1.0.6 至 1.0.8 的同 schema 合成库也由对应旧 worker 重开核对。验证覆盖显示／分级、搜索和主页、收藏和历史、下载偏好、缓存配额和旧快照。窗口配置保留同格式新增字段和较新格式原件，缓存索引改为持锁检查版本。本次类型检查、18 组离线、Rust fmt 和严格 Clippy 通过，Rust 默认库测试 720 项通过、17 项既有忽略、6 项既有回环限制过滤。真实日常库、账户钱包及普通 GUI 升级仍待实机。验收命令、容量边界和回退见[升级与恢复](docs/UPGRADE_RECOVERY.md#数据格式与每版升级验收)。

## 1.0.8 历史发行（2026-11-07）

Linux x86_64 AppImage 已发布为 [v1.0.8](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.8)，发行源码为 `0c65e878`，与本地 `3abab8a` 的源码树一致。已取回 9 项正式附件并逐项核对大小和 SHA-256。AppImage 为 124,094,968 字节，SHA-256 为 `6bae10345164760e923841fc60b17e7c09f5e8da0bc176e0c5342e9c73fe6c00`。

主线和发行 CI 均通过。本地复核了 152 项包内文件、启动布局和实际 worker 版本及摘要。普通窗口、真实站点和账号交互待实测。见[试用指南](docs/TRIAL.md#108-appimage2026-11-07)和[发行记录](docs/validation/appimage-1.0.8-2026-11-07.json)。

## 1.0.8 本地源码试用（2026-11-07）

Linux x86_64 普通 Release 已构建，包含详情页内计数、下载区整理、搜索框同步，以及页末预取时的高清加载修复。构建清单 268 项通过桌面启动布局校验，实际 worker 版本为 1.0.8，摘要 **fee752bf**，15,742,568 字节。使用本机 Electron 43，数据库仍为 schema 22。启动、数据位置和回退见[试用指南](docs/TRIAL.md#108-本地源码试用2026-11-07)。

完整离线检查 18 组通过，含实际 Release worker 的桌面管道。Rust fmt、严格 Clippy 和资源定向测试通过，资源组 121 项通过、1 项既有忽略。普通 Electron 界面和真实站点交互待试用。源码快照位于 `.tools/snapshots/2026-11-07-1.0.8-local-trial/`。

<a id="107-当前发行2026-11-07"></a>

## 1.0.7 历史发行（2026-11-07）

**1.0.7 Linux x86_64 AppImage已提交主线并发布[v1.0.7](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.7)**。发行源码`83733073`、树`6152ca41`，与本地提交`49d0f9b`等价。本地`releases/1.0.7/`已取回9项正式附件并逐项核对大小和SHA256；AppImage为124,086,776字节，SHA256 **3fd6434491dc0690f38add560e65641052cbdf3f159355e664d8e6e4f80286ff**，随包worker **b54b99e7**（15,562,640字节）。完整身份与验证见[发行记录](docs/validation/appimage-1.0.7-2026-11-07.json)。

最终主线／发行CI均成功。首次发行被zlib官网源码摘要不符拦下；改用上游固定v1.3.2 GitHub附件、保持原SHA256后重新完整检查并发布，旧工具锁与失败证据保留。无新增依赖、数据库迁移或站点／账号业务改动，仍为schema22；历史附件及业务数据保留。源码普通Release／debug各268项输入／产物均核验通过，本地worker **d548b532**／**4ae8ccad**与CI随包身份分别登记。README保留用户精简结构。

原「收藏标签」按钮与收藏页现支持纯 `score:>30` 及完整查询条件；移除多标签选择弹窗。单标签保持跨站，组合搜索保留原站点，打开沿用当前分级；既有管理／主页和存量数据保留。

按追加反馈，已移除列表上方的搜索结果／条件／排序栏，完整条件回显到单行搜索框（如`score:>=31 order:score`）；支持直接编辑、删除和带条件的标签补全，筛选修改同步回显。收藏／历史／前进后退恢复完整表达式；热门／最新仍只高亮默认列表，不新增页签。

下载面板改为紧凑分隔列表：文件名与状态同排，来源／版本／体积／尺寸集中展示，主要操作随状态显示；路径、任务号及辅助核验收进详情。设置默认折叠，活动进度、异常原因与未确认提示保留。宽窗口普通完成记录约64px高，400px按内容换行且无横向溢出；布局与操作仅有合成界面验证，不冒作真实下载。

本次完整离线18组、类型0错误／0警告、fmt／严格Clippy、Rust默认797／全特性796项通过（各17项原有忽略、零过滤）；实际普通Release worker的198项JavaScript＋7项Python与受控合成worker2项通过，含双站查询收藏重启持久化。沙箱曾禁止6项回环监听，按授权在允许监听的环境完整重跑通过。浏览器合成界面检查了深浅主题、1280／760／400px、日期切换位置、筛选与设置对齐、跳页数字及系统标题栏回退；不作为普通Electron、真实账号、KDE原生窗口或高DPI验收。完整证据见[记录](docs/validation/ui-alignment-1.0.7-2026-11-07.json)，入口／数据／回退见[试用指南](docs/TRIAL.md#107-appimage2026-11-07)。最终产物证据见[1.0.7发行记录](docs/validation/appimage-1.0.7-2026-11-07.json)。

## 1.0.6历史发行（2026-11-06）

**1.0.6 Linux x86_64 AppImage已提交至main并发布[v1.0.6](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.6)**，发行源码`68984cfd`，等价源码树`8d5ed22e`。本地`releases/1.0.6/`已取回9项正式附件并逐项匹配Release大小与SHA256；AppImage为124,090,872字节，SHA256 **89a7d34d8a79ebf2b05a324f8774a506a112b3563a47f07d02ad6200e19e258b**，随包worker **b42b4826**（15,572,160字节）。完整身份见[发行记录](docs/validation/appimage-1.0.6-2026-11-06.json)。

包括Material与可记忆磨砂开关、48px搜索／操作标题栏、主题站点菜单和任务栏图标、精简K验证提示、收藏标签独立页、连续看图及热门／最新5分钟列表复用。SQLite21→22；首次启动前正常退出并备份完整随包数据目录，回退1.0.5须恢复升级前完整备份。1.0.5附件和业务数据保留，源码与随包数据仍独立；见[发行说明](docs/releases/appimage-1.0.6.md)和[升级恢复](docs/UPGRADE_RECOVERY.md)。

最终主线／发行两条CI均成功：离线18组，类型0错误／0警告，Rust默认797／全特性796，各17忽略、0过滤，fmt与严格Clippy、实际worker197项JavaScript＋7项Python、受控合成worker2项通过。本地另验150项payload、268项构建清单、全部非.tools源码输入、布局与实际worker身份。首次工具continuous下载摘要变化被拒，改用官方固定1.9.1；第二次测试清理竞态修复并连续20次通过后，最终完整CI通过；过程见发行记录，不覆盖失败证据。

普通GUI、KDE标题栏／站点菜单／任务栏效果、真实钱包重启、缓存实际请求量、renderer沙箱／进程回收与CPU／PSS仍无本版新实测；不以CI替代。以下源码开发身份及旧候选保留历史范围，不混用为当前随包身份。

## 1.0.5历史发行

1.0.5已提交并发布到[现有私有仓库](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.5)。当时交付为 **1.0.5 Linux x86_64 AppImage**，分支`codex/1.0.5-ui`，发行源码`2091cf3`。本地`releases/1.0.5/`已取回与Release一致的9项附件；身份、源码等价树、两条CI及实际检查见[发行记录](docs/validation/appimage-1.0.5-2026-11-05.json)。1.0.4附件及业务数据保留，新版与1.0.4共用随包数据目录，不自动导入源码试用数据。

更新：2026-11-05。1.0.5包括紧凑收藏栏、通用彩色标签与原地管理、窄窗口热门换行、窗口尺寸恢复、设置和账号评分精简、Konachan挑战自动开窗与验证后刷新、20／100MiB JPEG／原图、完整源站下载文件名，以及旧成功下载／已确认评分记录自动淘汰和取消收藏元数据回收。源码与早期候选证据见[界面记录](docs/validation/ui-feedback-1.0.5-2026-11-05.json)和[长期维护记录](docs/validation/storage-retention-2026-11-05.json)。新普通GUI／真实钱包重启／renderer沙箱与进程回收／CPU和PSS仍无新增实测，不以CI替代。

1.0.4历史发行与源码清理结果保留于[旧发行记录](docs/validation/appimage-1.0.4-2026-11-05.json)和[清理记录](docs/validation/retired-tools-cleanup-2026-11-05.json)，不改写旧产物身份。

## 1.0.6 历史源码开发版（2026-11-06）

**当时源码试用为1.0.6 Material界面＋设置／发现缓存版**，分支`codex/material-glass-ui`。普通Release与debug均包含收藏标签页、连续看图、Konachan紧凑验证区、任务栏品牌图标与48px搜索／导航／操作合并标题栏；保留原生窗口按钮和系统标题栏启动回退。远端验证窗口、安全配置及依赖未变。

透明开关已通过SQLite迁移22持久保存，重启读取上次选择，系统减少透明偏好仍优先。公开热门／最新可复用5分钟内的列表快照和已有图片URL缓存，最多4份发现状态；刷新、账号变化、清缓存和验证恢复使相关缓存失效。列表复用重新签发资源许可，保留分页／滚动和查询历史，不保存旧租约或个人评分。边界见[架构](docs/ARCHITECTURE.md#发现列表复用与显示设置2026-11-06)。

本轮离线18组（前端13＋工具5）通过，类型0错误／0警告，导航30项；实际debug worker管道197项JavaScript＋7项Python通过、0跳过。Rust默认791／全特性790通过，各17忽略、6项既有回环端口沙箱过滤；fmt与严格Clippy通过。普通Release／debug各268项布局与实际worker身份核验通过；前端JS **a4e28ae5**、CSS **f83c11b5**，worker分别为 **96e8874c**（15,742,568字节）／**23723c7c**（169,164,032字节）。完整身份及首次Rust受限经过见[记录](docs/validation/storage-display-discovery-cache-1.0.6-2026-11-06.json)。

入口为`bash scripts/run-electron-trial.sh`，debug加`--debug`，沿用`.tools/electron-d1/`。本次构建／测试未打开日常数据或访问真实账号；升级前须正常退出并备份源码数据，旧schema21源码worker不能直接读取升级后的22。已发布AppImage及其独立数据未修改；此处记录为发布准备前的源码检查。Work禁用本地浏览器、无桌面访问，真实GUI中的透明重启、发现缓存请求量、账号失效、布局／拖动／高DPI及CPU／PSS仍待同版实测；旧CUA／GUI证据不外推本轮。操作和回退见[指南](docs/TRIAL.md#106-material界面源码试用2026-11-06)。

以下保留同日先前构建和证据身份，不作为当前程序身份。

追加收藏标签独立页已实现，普通浏览移除收藏栏；搜索工具栏保留单标签直接收藏／多标签弹出选择，管理、主页及旧书签复用原数据。前进／后退可恢复标签页和列表位置，快照／恢复失败保留当前页可重试。完整前端离线13组通过，导航24项（本次复查新增6项）；类型0错误／0警告。当前收藏标签试用入口为 `bash scripts/run-electron-trial.sh --debug`，debug清单264项逐字节核对通过，前端JS **28b6fdc6**、worker仍为 **9c88a252**。本轮仅重建debug，以下普通Release及先前GUI证据不含新增标签页；Work设置禁用本地浏览器，可视布局及普通Electron交互尚待验。详见[标签页记录](docs/validation/saved-tags-page-1.0.6-2026-11-06.json)与[试用操作](docs/TRIAL.md#106-收藏标签独立页源码debug2026-11-06)。

本轮分支`codex/1.0.6-viewer`，版本清单已统一为1.0.6。详情页首／页末预加载相邻页（缓存／在途请求复用）、主分页／网格定位同步、A／D切图和S三星评分已实现；复用现有分页、五页窗口和账号评分流程。已生成源码普通Release（worker **ec71ff07**，15,771,000字节）与debug（**9c88a252**，169,151,464字节），两份清单各264项，构建收尾均核对实际worker身份。默认入口`bash scripts/run-electron-trial.sh`，debug加`--debug`；沿用`.tools/electron-d1/`，无数据库迁移。

本轮完整离线18组、类型0错误／0警告通过；导航14项、编译后真实Svelte生命周期4项通过。首次画质改为初始化即选择，只有当前图片许可／路径变化才重置；同图补页保留手选原图、已完成与失败状态。完整App的CUA合成界面已确认首次／切图高清、手选原图、缩放复位、S三星、本地收藏、Ctrl＋S保存、相邻页只请求一次、跨页后主页码及返回当前图焦点；具体方法和限制见[生命周期记录](docs/validation/viewer-lifecycle-1.0.6-2026-11-06.json)。两份源码构建各264项逐字节核对通过，当前前端JS摘要 **528ccd5f**；worker未变，不能仅凭worker摘要区分这些界面修改。

用户报告的真实源站首次高清现象未在合成环境直接复现；已调整初始化与状态隔离，但仍待同版本普通Electron实机确认。合成图片／账号／评分／下载不作为真实传输或源站写入证据。首次切片的实际debug worker管道证据沿用，Rust业务与Electron安全／资源限制未变；未连接真实账号或修改业务数据。未提交、推送或发布1.0.6 AppImage；已发布版本仍为上方1.0.5，回退与操作见[试用指南](docs/TRIAL.md#106-连续看图源码普通release2026-11-06)。

## 1.0.5 已发布程序与历史源码候选

1.0.5追加三项布局反馈及长期使用维护已实现并重建源码普通Release：紧凑收藏栏、热门换行、窗口尺寸恢复，以及旧成功下载／已确认评分记录按容量自动淘汰、取消本地收藏清理专属元数据。当前普通Release／debug各264项；普通GUI和真实长期资源采样仍待验，布局见本轮记录的`followupCompactWindow`，维护策略与积累回归见[长期维护记录](docs/validation/storage-retention-2026-11-05.json)。

- 已发布1.0.5 AppImage：124,070,392字节，SHA-256 `27105be741e36f59be10f399fde5a2845da88cbe7827cd14b26bdff847570c83`；随包worker **804ec59d**，15,595,216字节。Ubuntu CI与以下本机源码构建分开登记。当前1.0.5试用入口为 `bash scripts/run-electron-trial.sh`，普通Release worker **377ccd22**、15,770,168字节；加`--debug`使用 **b68da5b3**、169,129,408字节。两份清单各绑定264项布局，身份与实际管道均已核对；与已发布AppImage分开记录。
- AppImage入口：`releases/1.0.5/animewallpapers-1.0.5-x86_64.AppImage`；包含锁定Electron43.8.6，无需全局Electron／Node。提取后148项文件校验、布局与实际worker身份通过。依赖见`native-requirements.txt`，不沿用旧AppImage的Ubuntu验证。本地交付已替换为实际发布附件；本机预检包独立保存在`.tools/appimage-build/1.0.5-local-preflight/`，不按版本号混用。
- 源码入口仍为`bash scripts/run-electron-trial.sh`，debug加`--debug`。源码数据仍在`.tools/electron-d1/`；随包数据在`${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。不自动导入正式1.0.3或源码试用数据。
- 两种入口默认开放K普通星级评分；AppImage只读用`ANIMEWALLPAPER_K_API_WRITE=0 ./animewallpapers-1.0.5-x86_64.AppImage`，源码用`--konachan-read-only`。不扩大真实测试账号／动作授权，不自动提交或重放旧队列。

操作、数据与回退见[使用指南](docs/TRIAL.md#105-appimage2026-11-05)，完整证据见[本轮记录](docs/validation/desktop-api-runtime-retirement-2026-11-05.json)。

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

1.0.5两条CI均成功：完整离线18组，Rust默认795／全特性794通过，各17忽略、0过滤，fmt与严格Clippy、实际worker管道及打包通过。本地9项附件、148项payload、259项源码输入、布局和实际worker再次核对通过；详见本页发行记录。

以下保留1.0.4发布及清理阶段的证据；1.0.5本机普通Release的实际worker／离线／浏览器合成检查、Y原图正文及未验边界见[本轮记录](docs/validation/ui-feedback-1.0.5-2026-11-05.json)。

- 完整离线19组通过，前端类型0错误／0警告；实际默认debug与普通Release各185项桌面JavaScript、7项Python通过，0跳过；受控实际worker合成2项通过。Rust默认779／全特性778项通过，各17忽略、6项既有回环端口沙箱过滤；fmt与严格Clippy通过。退役专属测试随旧实现删除，现行API／安全／资源／存储检查保留。
- 新包146项校验和、锁定运行时／加密fuse、实际worker身份和无缺失动态库通过。一次布局约11.8ms、无GUI worker身份及停止约17.8ms，仅限该离线探测，不代表首屏／收藏或CPU／PSS。
- 当前工具无法访问桌面会话；直接Electron运行时检查因沙箱`shutdown EPERM`终止，未禁用沙箱或重复请求。新产物普通GUI、实际renderer沙箱／进程树、真实钱包重启和CPU／PSS仍未新增证据，不能用旧反馈替代。
- 发布CI完整检查通过：Rust默认785／全特性784，各17忽略、0过滤；fmt／严格Clippy、完整离线19组及普通Release实际worker185项JavaScript＋7项Python通过。9个发布附件大小／SHA均核对，本地已取回相同字节并复验146项payload、布局与实际worker。
- 用户已将故障恢复专项后移至正式使用后的反馈，不作为本轮代码／出包前置。现有取消、撤权、未知结果先只读核验、文件事务与数据保护保留；未测项目不冒记通过，见[TODO](TODO.md)。
- 许可证已按当前锁重建：Rust143条／npm73条；2条既有已安装缺独立原文、25条未安装包仅锁证据保留。rolldown通过项目缓存离线验签；Electron许可随包，应用／图标仅沿用本机私有使用范围。

1.0.4退役与发布阶段未操作真实账号、未新增源站请求／真实写入、未搬移业务数据。已按用户授权提交并同步源码，发布与清理结果见本页发行记录；没有合并main或改变仓库可见性。源码检查点及实际经过见[维护日志](docs/DEVELOPMENT_LOG.md)。
