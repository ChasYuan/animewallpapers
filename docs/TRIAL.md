# 1.0.13 正式 AppImage（2026-11-22）

从 [v1.0.13 发布页](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.13) 下载 AppImage 和 `SHA256SUMS`，放在同一目录。仓库本地副本位于 `releases/1.0.13/`。在文件所在目录执行以下命令。

```bash
sha256sum --ignore-missing -c SHA256SUMS
chmod +x animewallpapers-1.0.13-x86_64.AppImage
./animewallpapers-1.0.13-x86_64.AppImage
```

环境限制 FUSE 挂载时，在启动命令末尾加 `--appimage-extract-and-run`。1.0.12 和 1.0.13 沿用相同的正式版数据目录及 schema 22。升级前正常退出并备份数据目录和外部下载。回退时关闭 1.0.13，再启动保留的 1.0.12 正式 AppImage。数据位置与备份步骤见[升级与恢复](UPGRADE_RECOVERY.md)，本版改动见[发行说明](releases/appimage-1.0.13.md)。

# 1.0.13 界面修缮源码试用（2026-11-22）

正常关闭正在使用的版本，从仓库根目录启动普通源码 Release。

```bash
bash scripts/run-electron-trial.sh
```

在设置的「外观与浏览」中切换跟随系统、浅色或深色，查看图库信息栏、详情画质和下载状态。若系统启用了减少动态效果，弹窗直接出现，开关即时切换。程序身份可在帮助中核对，[当前状态](../STATUS.md)列有对应构建。

本版沿用源码试用目录 `.tools/electron-d1/` 和数据库 schema 22。需要返回日常正式版时，关闭试用窗口并运行 `./releases/1.0.12/animewallpapers-1.0.12-x86_64.AppImage`。正式版使用自己的数据目录，试用期间新增的本地收藏和设置保存在源码试用目录。

# 1.0.12 正式 AppImage（2026-11-18）

关闭旧版本并备份日常数据与外部下载后，可在仓库根目录运行以下命令。另可从 [v1.0.12 发布页](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.12) 下载同一份 AppImage 和校验文件。

```bash
cd releases/1.0.12
sha256sum --ignore-missing -c SHA256SUMS
./animewallpapers-1.0.12-x86_64.AppImage
```

正式包内置 Electron 43.8.6。无 FUSE 可追加 `--appimage-extract-and-run`。日常数据继续使用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，数据库为 schema 22。需要回退时正常关窗，再运行保留的 1.0.11 正式 AppImage。双站记住登录与恢复入口见[发行说明](releases/appimage-1.0.12.md)。

# 1.0.12 本机源码试用（2026-11-18）

在仓库根目录启动普通 Release。

```bash
bash scripts/run-electron-trial.sh
```

此入口使用本机 Electron 43 和原源码试用目录 `.tools/electron-d1/`。AppImage 的日常数据库和钱包条目按另一数据目录隔离。要核对记住登录，在源码版账号面板勾选「记住登录」，正常关闭主窗口，重开并进入同一站点查看账号身份。网络或钱包恢复后，两站都可在账号面板的恢复区域选择「恢复已保存登录」。关闭正在恢复的面板会取消本次操作；需要清除已保存的登录时使用退出账号。

回退时关闭源码版，在仓库根目录运行 `./releases/1.0.11/animewallpapers-1.0.11-x86_64.AppImage`，使用原 AppImage 数据。后文同名源码启动命令随工作树版本变化。实测结果见[当前状态](../STATUS.md)。

# 1.0.11 CI重发候选（2026-11-11，尚未发布）

已取回并核验CI构建的同版优化包。先正常关闭旧窗口，再运行：

```bash
/home/shirushi/Projects/animewallpaper/.tools/appimage-build/1.0.11-republish-ci/animewallpapers-1.0.11-x86_64.AppImage
```

无FUSE追加 `--appimage-extract-and-run`。沿用原AppImage数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，schema22不变；回退时关闭新包，启动保留的 `releases/1.0.11/animewallpapers-1.0.11-x86_64.AppImage`。GitHub当前仍提供旧正式包，重发受阻原因及精确身份见STATUS。

# 1.0.11 新拟物层级优化试用（2026-11-11）

包含详情分区／标签／下载行阴影简化、设置选中态强化、下拉选项与搜索图标调整、详情文字可读性优化。先正常关闭旧窗口，再运行：

```bash
/home/shirushi/Projects/animewallpaper/.tools/appimage-build/1.0.11-material-polish/animewallpapers-1.0.11-x86_64.AppImage
```

无FUSE时追加 `--appimage-extract-and-run`。版本仍为1.0.11，沿用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，schema22不变。回退时正常退出新包，再启动下方保留的详情分级修正包或正式包。包校验通过，普通GUI视觉待确认；重点核对深浅主题的选中态、详情标签层次及窄窗口文字。身份见[STATUS](../STATUS.md)。

# 1.0.11 详情分级修正试用（2026-11-11）

包含等宽中文分级徽标及“我的图库”按钮修正。正常退出旧窗口后启动：

```bash
/home/shirushi/Projects/animewallpaper/.tools/appimage-build/1.0.11-detail-rating/animewallpapers-1.0.11-x86_64.AppImage
```

无FUSE时追加 `--appimage-extract-and-run`。程序仍为1.0.11，数据沿用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，schema22不变。回退时正常退出试用包，再运行下方保留的1.0.11正式包。包身份与验证边界见[STATUS](../STATUS.md)，普通窗口分级布局待试用确认。

# 1.0.11 正式 AppImage（2026-11-10）

本地正式附件位于 `releases/1.0.11/`，也可从 [v1.0.11](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.11) 下载。先正常退出旧版并备份数据，再运行：

```bash
cd /home/shirushi/Projects/animewallpaper/releases/1.0.11
sha256sum --ignore-missing -c SHA256SUMS
./animewallpapers-1.0.11-x86_64.AppImage
```

无FUSE时追加 `--appimage-extract-and-run`。随包Electron43.8.6，程序显示1.0.11，schema22。数据沿用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，源码试用 `.tools/electron-d1/` 数据独立。回退时退出新版后运行保留的1.0.10，必要时恢复备份。S／↓会提交源站三星评分。完整身份和未验边界见[STATUS](../STATUS.md)。

# 1.0.11 UI 升级源码试用（2026-11-09）

最新源码试用已包含右栏25%及布局细化：标准图库横向卡片和单行信息、详情顶部分组、设置右侧开关与缓存状态横排、下载目录默认展开。保持原启动命令，关闭旧窗口后重新启动。

同日已更新14–17布局结构调整，启动入口不变。关闭旧窗口后重开，逐页核对主界面分组与居中分页、详情主辅比例与横向四版本下载、居中双栏设置、下载列表状态列与底部清理；窄窗口仍保留滚动和所有恢复入口。自动GUI受环境限制，尚未取得视觉验收证据。

同日已更新深色材质修订，启动命令不变。请关闭旧窗口后重新启动，切到深色或系统深色，核对导航、评分、搜索框和下载按钮的凸起／悬停／按下反馈；深色弹层使用实色表面，浅色仍保留局部透明选项。

正常退出旧窗口，备份 `.tools/electron-d1/` 后，在仓库根目录启动普通Release：

```bash
bash scripts/run-electron-trial.sh
```

若启动报 `desktop_build_changed`，先在仓库根目录用现有项目工具链完整重建。重建成功后重新启动。

```bash
PATH="$PWD/.tools/pinned-node-bin:$PATH" npm run build:desktop
```

使用本机Electron 43，程序应显示1.0.11。身份见[STATUS](../STATUS.md#1011-ui-升级源码试用2026-11-09)。源码数据继续使用 `.tools/electron-d1/data/`，配置为 `.tools/electron-d1/profile/`；schema 22不变，不导入AppImage数据。下方历史章节中的同一源码启动命令现在也启动1.0.11，不能据旧章节标题判定版本。

集中核对搜索旁星形收藏按钮、双站与随机入口，以及详情横／竖图、无标签／大量标签、读取失败和切图时的位置。标签只在底部内部滚动，窄矮窗口可滚动上方内容；下载四种现有版本均保留，不因模拟图只画三行而删除Sample。S／↓是源站三星评分，不是本地收藏；Shift＋方向键继续平移，下载通过具体版本按钮。设置、下载、资料与账号恢复入口继续使用原逻辑。普通窗口、真实评分和短时资源表现本轮尚未验收。

回退时退出源码试用，运行保留的 `.tools/appimage-build/1.0.10-status-tone-trial/animewallpapers-1.0.10-x86_64.AppImage`，无FUSE加 `--appimage-extract-and-run`；该包使用原有独立AppImage数据目录，不会自动读取本次源码数据。原源码1.0.10的UI、worker和构建清单另保留在 `.tools/ui-1.0.11/rollback-1.0.10/`，仅作恢复材料，不在1.0.11工作树内混用旧worker／清单。未修改系统钱包、业务数据或正式AppImage。

# 1.0.10 正式 AppImage（2026-11-09）

从 [v1.0.10 发布页](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.10) 下载 AppImage 和 SHA256SUMS，运行 `sha256sum --ignore-missing -c SHA256SUMS` 核验。正常退出旧版并备份随包数据目录后，赋予执行权限并启动；无 FUSE 时追加 `--appimage-extract-and-run`。沿用 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`，schema 22 不变。回退时退出新版并运行原 1.0.9，必要时恢复备份。正式摘要见 [STATUS](../STATUS.md)；下方本地候选和源码身份仅为历史记录。

# 翻图响应源码试用（2026-11-09）

正常退出旧窗口并备份 `.tools/electron-d1/` 后，在仓库根目录运行 `bash scripts/run-electron-trial.sh`。这是 1.0.10 普通 Release，使用本机 Electron 43，前端 `index-Dm6m42de.js`；同日追加缩略图分级短文案“安全／可疑／露骨／未知”，悬停显示完整分级。本次没有更新 AppImage。

核对 A/D、方向键长按、快速反向、跨页与恢复后的连续跳图。历史慢写入不阻塞切图，最多四个在途；满额或失败会显示提示，当前图可重试保存。收藏写入只保留一步翻图目标，关闭详情仍等待已发出的写入完成。偶发长时间卡死尚未实机复现，不能保证其所有原因已消除。

源码数据沿用 `.tools/electron-d1/data/`，配置为 `.tools/electron-d1/profile/`，不会导入 AppImage 的日常数据。回退时正常退出，再运行下方原颜色呼吸 AppImage，使用其原有独立数据目录；不要将源码试用结果误认为日常库／钱包已验收。

# 1.0.10 颜色呼吸 AppImage 试用（2026-11-08）

正常退出旧窗口后，在仓库根目录运行 `./.tools/appimage-build/1.0.10-status-tone-trial/animewallpapers-1.0.10-x86_64.AppImage`。无 FUSE 时追加 `--appimage-extract-and-run`。主界面刷新、详情切换高清和跨页时可核对背景色呼吸动效。

此包沿用原 AppImage 数据目录 `${XDG_DATA_HOME:-~/.local/share}/io.github.ChasYuan.animewallpaper.electron-trial/`。回退时先退出试用包，再运行原 `./releases/1.0.10/animewallpapers-1.0.10-x86_64.AppImage`。

# 界面状态呼吸动效源码试用（2026-11-08）

退出其他窗口后，在仓库根目录运行 `bash scripts/run-electron-trial.sh`。源码试用沿用 `.tools/electron-d1/data/` 和 `.tools/electron-d1/profile/`。主界面点刷新，或在详情切换高清画质、跨页，核对原控件的背景色变化。下载面板可核对状态色带和已知进度。构建身份见[当前状态](../STATUS.md#界面状态呼吸动效源码试用2026-11-08)。

# 1.0.10 本地 AppImage（2026-11-08）

退出旧窗口后，在仓库根目录运行 `./releases/1.0.10/animewallpapers-1.0.10-x86_64.AppImage`。无 FUSE 时追加 `--appimage-extract-and-run`。数据位置及回退见[打包说明](releases/appimage-1.0.10.md)。

# 1.0.10 本地源码试用（2026-11-08）

正常退出已打开的版本后，在仓库根目录启动普通 Release，使用本机 Electron 43。

```bash
bash scripts/run-electron-trial.sh
```

打开图片后用左右键或 A／D 切图。详情评分栏从左到右是星级、同步和取消评分。同步按钮读取源站最新评分。若此前提交结果未定，同步先核验该记录。已生效时确认结果，源站仍是原评分时补交一次。加载时同步按钮有动效，悬停可查看状态。历史记录从账号面板查看。

源码试用沿用 `.tools/electron-d1/data/` 和 `.tools/electron-d1/profile/`，数据库仍为 schema 22。回退时先退出源码试用版，再启动下方 1.0.9 AppImage，使用它原来的独立数据目录。程序身份见[当前状态](../STATUS.md#1010-本地源码试用2026-11-08)。

# 1.0.9 AppImage（2026-11-07）

在仓库根目录运行 `./releases/1.0.9/animewallpapers-1.0.9-x86_64.AppImage`。无 FUSE 时加 `--appimage-extract-and-run`。随包数据目录、升级和回退见[发行说明](releases/appimage-1.0.9.md)。正式产物身份见[发行记录](validation/appimage-1.0.9-2026-11-07.json)。

# 1.0.9 本地源码试用（2026-11-07）

先正常退出其他版本并备份 `.tools/electron-d1/`。在仓库根目录使用本机 Electron 43 启动普通 Release。

```bash
bash scripts/run-electron-trial.sh
```

详情下载区直接选择预览图、Sample、JPEG 或原文件。用左右键或 A／D 连续切图，S 评为 3 星。试用时可核对横图与竖图切换、窄窗口长短标签混排，以及页尾剩一两张时连续前进、反向和返回网格的位置。

源码试用库位于 `.tools/electron-d1/data/`，Electron 配置位于 `.tools/electron-d1/profile/`，数据库仍为 schema 22。回退时先退出源码版，再运行下方 1.0.8 AppImage，使用该包的独立数据目录。程序身份和验证范围见[当前状态](../STATUS.md#109-本地源码试用2026-11-07)。

# 1.0.8 AppImage（2026-11-07）

在仓库根目录运行 `./releases/1.0.8/animewallpapers-1.0.8-x86_64.AppImage`。无 FUSE 时加 `--appimage-extract-and-run`。随包数据目录、数据库兼容与回退见[发行说明](releases/appimage-1.0.8.md)。

# 1.0.8 本地源码试用（2026-11-07）

复现下列试用需恢复该版源码快照。先正常退出其他版本。在仓库根目录启动普通 Release，使用本机已有的 Electron 43。

```bash
bash scripts/run-electron-trial.sh
```

详情可核对页内计数、跨页和下载区。回到主列表后可核对点击图片标签、提交搜索、切换分级和热门时段时的搜索框回显。

本版沿用源码试用根 `.tools/electron-d1/`，业务库在 `data/`，Electron 配置在 `profile/`，数据库仍为 schema 22。先备份源码试用数据。需要回到 1.0.7 时，正常退出后可启动下方独立的 1.0.7 AppImage，使用其原有数据。

# 1.0.7 AppImage（2026-11-07）

发行入口为 `releases/1.0.7/animewallpapers-1.0.7-x86_64.AppImage`，发布页为[v1.0.7](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.7)。9项正式附件已取回并匹配Release摘要，启动、数据目录和恢复见[发行说明](releases/appimage-1.0.7.md)。升级前正常退出并备份完整业务目录及外部下载；本版与1.0.6共用schema22，无新增迁移，旧版附件保留。完整回归与打包验证见[记录](validation/appimage-1.0.7-2026-11-07.json)；普通Electron／KDE、高DPI、真实钱包重启与真实下载仍待确认。

```bash
chmod +x releases/1.0.7/animewallpapers-1.0.7-x86_64.AppImage
./releases/1.0.7/animewallpapers-1.0.7-x86_64.AppImage
```

无FUSE时追加 `--appimage-extract-and-run`。源码入口与随包数据继续独立，以下保留源码试用说明及历史入口。

# 1.0.7 界面对齐源码试用（2026-11-07）

七项反馈的源码普通Release已准备，在仓库根目录执行`bash scripts/run-electron-trial.sh`；debug使用`bash scripts/run-electron-trial.sh --debug`。版本、构建身份和实际验证范围见[STATUS](../STATUS.md#107-当前发行2026-11-07)。重点核对胶囊与箭头留白、日期点击不跳位、导航区刷新、控件等高、筛选／设置对齐与跳页数字；400px／760px、深浅主题已有浏览器合成检查，KDE与高DPI普通Electron仍待实测。

追加需求继续使用原「收藏标签」按钮：搜索框输入 `score:>30` 并回车应用，再点「☆ 收藏标签」，即可在原收藏页打开。多标签与其他已应用条件一并保存，不再弹出单标签选择器。纯单标签在当前站点搜索，组合条件按收藏时的站点恢复；打开继续沿用当前内容分级。管理、重命名、排序、删除和主页复用原功能。

追加搜索框回显优化：条件只在单行搜索框显示，已移除列表上方的搜索结果／条件／排序栏。`score:>30`应用后等价显示为`score:>=31`；直接删除条件并回车即移除该约束，筛选面板修改同步回显。收藏、历史与前进／后退恢复完整表达式；搜索时热门／最新均取消高亮，点击最新清除条件。长表达式在输入框内横向编辑，悬停可查看完整内容，不新增工具行。日期／投稿者／数量可回显为`date:2026-11-01..2026-11-07 user:name limit:48`，分级仍由原全局控件表达。

追加下载面板优化：宽窗口以紧凑两行显示文件名、状态和元信息，右侧只突出当前主要操作；点击「详情」查看完整路径、任务号和辅助核验，文件名仅视觉省略。顶部「下载设置」展开画质／目录操作；刷新位于标题栏，分页保留最新／上一页／下一页。传输显示阶段与体积，错误及待核验原因不折叠，清理仍先审阅且保留图片。请在同一普通窗口确认打开、取消、核验重试及分页；本轮未新增真实文件操作验收。

先正常关闭其他版本并备份`.tools/electron-d1/data/`及外部下载文件；沿用源码数据根`.tools/electron-d1/`，不导入随包AppImage数据。1.0.7无新增迁移，数据库仍为22；若回退1.0.6，应在独立工作区使用匹配的源码／构建和已备份的数据，不把1.0.7清单与旧worker混用。已发布的`releases/1.0.6/`与随包数据保持独立，入口见下方。同版正式AppImage现已发布，入口见上方。

# 1.0.6 AppImage（2026-11-06）

发行入口为`releases/1.0.6/animewallpapers-1.0.6-x86_64.AppImage`，发布页为[v1.0.6](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.6)。启动、数据目录与首次升级备份见[发行说明](releases/appimage-1.0.6.md)。schema22不能直接交给1.0.5；正常退出、另存当前数据并恢复升级前完整备份后再回退。源码试用与随包数据目录保持独立。当前发布状态和未验边界以[STATUS](../STATUS.md)为准。

# 使用指南

以下保留历史[1.0.5 AppImage](https://github.com/ChasYuan/animewallpaper/releases/tag/v1.0.5)，入口为`releases/1.0.5/animewallpapers-1.0.5-x86_64.AppImage`；1.0.4及历史证据继续保留，当前交付身份见[STATUS](../STATUS.md)。


1.0.6历史源码普通Release与debug均为下方Material界面；其后的同日章节保留先前功能与构建身份，历史反馈见[验证索引](validation/README.md)。

## 1.0.6 Material界面源码试用（2026-11-06）

先正常关闭其他版本。本轮新增数据库迁移22：首次启动前备份完整`.tools/electron-d1/data/`目录和外部下载文件；旧schema21源码worker不能直接读取升级后的22，源码降级需在关闭应用后恢复对应升级前数据备份。随后在仓库根目录运行：

```bash
bash scripts/run-electron-trial.sh
```

需要debug时加`--debug`，两种构建都包含新版界面、收藏标签页和连续看图。程序版本仍为1.0.6；本轮前端JS **a4e28ae5**、CSS **f83c11b5**，两份清单各268项；worker为普通Release **96e8874c**、debug **23723c7c**。继续依赖本机Electron43，数据位于`.tools/electron-d1/`，数据库将迁移到22，不导入AppImage数据。

主导航、搜索、查看器及通用面板统一为圆角Material风格；标签保留类别色边，浮动面板使用局部磨砂。在设置的外观分组中可关闭「透明与磨砂效果」，即时恢复实色；现在选择与主题／网格密度一起保存到本机，重启保持上次选择，系统减少透明偏好优先生效。保存未确认时保留原有提示与重试入口。玻璃仅展示应用内部背景，不能透出桌面壁纸；图片舞台与虚拟网格不做模糊。

热门与最新切换优先复用本次运行5分钟内的成功列表，保留已加载的分页窗口和滚动位置，最多4份状态。追加页、切回和读取不会延长时效；超过时效、快照被释放或无法恢复时重新请求。刷新按钮强制从源站读取并使本站发现缓存失效；账号操作、清缓存及验证恢复也会失效相关代次。随机、标签／高级筛选和空／失败列表不进入发现缓存，原前进后退仍可恢复其导航。图片正文沿用既有URL内存／磁盘缓存，容量淘汰后仍可能重新下载；不缓存个人评分或旧资源许可。

任务栏图标已接入同一品牌图，Linux桌面身份与现有`animewallpapers.desktop`启动项对应。正常退出旧窗口后重新运行上述入口；没有改动现有启动项的Exec／Icon或已发布AppImage，源码构建的任务栏实际显示仍待桌面确认。

Linux主窗口现使用48px一体化标题区与原生窗口控制按钮，跟随App主题；搜索、前进后退、帮助／设置／账号／下载已并入同一行，不再单独占工具栏。760px及以下将搜索与导航移到第二行，避免挤压原生窗口按钮。品牌／空白区拖动，输入框及操作按钮不触发拖动。试用时核对搜索输入／IME／候选选择与标题区拖动／双击、最小化／最大化／还原／关闭、设置与看图面板顶部、窄窗口／高DPI以及关闭后尺寸恢复；这些原生行为尚未实机验收。远端验证窗口仍保留系统标题栏。

需要恢复系统标题栏时先正常关闭应用，再执行；这只影响本次启动，不改设置或数据：

```bash
ANIMEWALLPAPER_SYSTEM_TITLEBAR=1 bash scripts/run-electron-trial.sh
```

Konachan验证提示已精简：列表失败时只显示紧凑错误与「打开官网验证」按钮，验证仍自动弹窗并在通过后刷新。手动打开后如果没有恢复，可展开「验证后仍未恢复？」进行一次显式核验；限流请等待后再试。账号菜单内的恢复入口保留，列表中不再显示整块网页会话说明及关闭窗口按钮。

完整离线18组、Rust默认／全特性（各6项回环端口沙箱过滤）、fmt／严格Clippy及两种构建通过；Work禁用本地浏览器、无桌面入口，本轮没有可视／普通Electron或资源实测。试用重点为深浅主题、窄窗口／高DPI、搜索候选和各弹层、看图／标签原有动作，以及透明切换后的阅读与滚动。没有新增真实账号或源站写入验证；评分仍需按原有许可与恢复流程操作。

回退前正常退出源码版，再运行已发布1.0.5 AppImage；其数据目录与源码版独立，旧版不会自动读取本次源码数据。改造前源码检查点在`.tools/snapshots/2026-11-06-before-material-glass-ui/`，只用于恢复源码，不包含业务数据；没有覆盖1.0.5附件或发布新AppImage。

## 1.0.6 收藏标签独立页源码debug（2026-11-06）

正常关闭其他版本，在仓库根目录运行 `bash scripts/run-electron-trial.sh --debug`。沿用本机Electron43及`.tools/electron-d1/`数据，无数据库迁移；debug清单264项核对通过，worker **9c88a252**、前端JS **28b6fdc6**。普通Release尚未包含本次标签页。

热门、最新旁新增「收藏标签」页，点击彩色标签在当前站点搜索；前进／后退可在标签页与图片列表之间返回并恢复位置。普通浏览不再显示收藏栏，搜索工具栏的「☆ 收藏标签」单标签直接添加，多标签弹出选择。标签页内可管理名称、排序、多选删除和默认主页，旧组合书签继续标注并按原条件打开；空页说明添加方法，读取失败可刷新，恢复失败保留当前页面后重试。

完整前端离线13组通过；普通Electron和窄窗口／深浅主题可视验收待补，记录见[标签页验证](validation/saved-tags-page-1.0.6-2026-11-06.json)。本轮未访问真实账号或源站。回退时正常关闭源码版，再启动已发布1.0.5 AppImage；两者数据目录独立，不自动互相导入，旧包不含该页面。

## 1.0.6 连续看图源码普通Release（2026-11-06）

先正常关闭其他版本，从仓库根目录运行`bash scripts/run-electron-trial.sh`。当前普通Release worker **ec71ff07**，debug **9c88a252**（加`--debug`）；依赖本机`/usr/lib/electron43/electron`，数据继续使用`.tools/electron-d1/`。两份清单各264项、实际worker身份与离线检查通过，普通Electron GUI和真实账号动作待验。

详情浏览到当前页最后一张时即自动预加载下一页，到第一张时同理预加载上一页；当前图片保持不变，已缓存的相邻页不会重复加载。随后点击“下一张”或按右键／D即可继续，左键／A可向前浏览；切页时若预加载仍在进行则复用同一请求。主列表页码及网格位置跟随当前图，关闭详情后焦点回到该图。预加载时仍可切图，返回其他图片不会被迟到结果拉回。加载失败保留当前图，不自动循环重试，再按同方向可重试；重复页没有新图时显示提示，可继续翻页。已到源站末页或离线有限列表时停止。

首次打开和切图都默认选择可查看的高清；补页保留当前画质，手选原图不会被同图元数据刷新覆盖。编译后Svelte与浏览器完整App合成回归见[记录](validation/viewer-lifecycle-1.0.6-2026-11-06.json)，真实源站首次高清仍待同版本普通Electron确认。

S将当前图片评为3星，与点击第三颗星共用账号许可和写后核验；需要已登录且评分读取完成。3星对应源站收藏，本地收藏独立。长按S不会重复提交，输入框与组合输入不触发；Shift＋方向键用于平移。评分结果未知时使用现有只读核验入口，不连续重发。

本轮无数据库迁移，不自动导入AppImage数据；关闭源码版后可运行下方已发布1.0.5 AppImage，两个入口数据独立。未生成或发布1.0.6 AppImage。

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

本节以下为1.0.5当时记录；当前同名源码启动命令已运行上方1.0.6，不再绑定本节旧worker。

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
