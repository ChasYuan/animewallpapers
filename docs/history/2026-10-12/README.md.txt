# animewallpapers

2026-10-12 当前方向：搜索 → 热门浏览 → 账号收藏读取 → 同步写回 → 下载。应用内设置壁纸暂缓，先支持本机CachyOS／KDE／Wayland原生试用；跨环境AppImage／GNOME／Mac打包后移，长期目标保留。首个搜索浏览试用的入口、功能与限制见[试用说明](docs/TRIAL.md)，Konachan交互验证候选见[会话方案](docs/KONACHAN_SESSION_PLAN.md)。图标使用与Moebooru固定版本一致的yande.re网站favicon，来源与许可见[图标说明](src-tauri/icons/README.md)。下方日期记录保留当时验收边界。

2026-10-12 最新推进：M3-02／M3-03 下载写盘核心已建立，专属线程／有界分块、取消清理、大小／格式边界／可选摘要核对、完整提交及重名保护通过12项新增测试；216项Rust、严格检查和正常Linux Release构建通过。Sample地址元数据已核实，但files.yande.re正文探测连接／TLS超时，高清／下载入口未开放；KDE仍锁屏，可见交互待验。见[写盘验证与阻碍](docs/validation/download-writer-2026-10-12.md)。

2026-10-12 最新接续：确认当前 KDE 锁屏为可见交互验收的明确阻碍，新增只读前置检查，性能采样在锁屏／桌面不可访问时不启动。独立两进程真实 JPEG 验证通过：两次 CDN 冷读、四次内存命中、重启后两次磁盘命中，缓存正文摘要与 40021 字节一致；不作为可见渲染或浏览流畅度验收。204 项 Rust 测试与严格检查通过，见[记录](docs/validation/preview-cache-live-2026-10-12.md)。M1 和跨平台验收仍保持部分完成。

2026-10-12 最新验证：新增独立真实 Rust→IPC 场景，API／网页／自动单图元数据、标签类型、缺图／分级拦截、三类标签前缀及6次CDN预览解码通过。Xwayland切换和窗口显示／恢复仍未解决WebView hidden，查看页／补全可见交互保持待验；全特性严格Clippy与正常Release构建通过，见[验证记录](docs/validation/desktop-metadata-2026-10-12.md)。本轮没有源站写入，不提升双站／跨平台验收状态。

2026-10-12 接续：标签补全自动模式加入有限一次API→网页回退，访问／接口／契约错误可回退，空结果／断网／限流／取消／繁忙不回退；共用8秒总预算。候选包含实际路径／回退标识，空候选也展示，旧响应与错误提示隔离。203项Rust、8项补全测试、类型检查、严格Clippy及Linux原生Release构建通过，见[记录](docs/validation/tag-fallback-2026-10-12.md)。真实API故障→网页桌面闭环只模拟，双站／跨平台仍缺，M2-02／M2-10保持部分完成。

2026-10-12 接续：yande.re网页标签前缀补全已接入，沿用300ms防抖、8项候选、键盘／排除标签和代次取消；只解析已验证的表格，不执行脚本。三次匿名实测覆盖普通／Unicode／空前缀结果，199项Rust、7项补全测试、类型检查、严格Clippy及Linux原生Release构建通过，见[记录](docs/validation/tag-webpage-2026-10-12.md)。自动API失败回退、可见桌面及双站／跨平台仍缺，M2-02／M2-10保持部分完成。

2026-10-12 接续：yande.re API列表与按ID重开改用v2＋include_tags，在同一次响应内补齐标签类型；保留网页／离线读取边界、查询和分级，无新增请求或账号字段。六次匿名实测覆盖两张图、Safe两页、分级隐藏与缺图；197项Rust、类型检查、严格Clippy及Linux原生Release构建通过，见[记录](docs/validation/api-v2-2026-10-12.md)。桌面交互／跨平台未验收，M2-03／M2-10保持部分完成。

2026-10-12 接续：M2-03网页标签类型已接入，按真实register_tags映射展示一般／画师／作品／角色；画师标签与投稿者分开，API／离线缺少类型时不推断，circle等未知类型保留原值并显示未确认。193项Rust、8项相关前端、类型检查、严格Clippy与Linux原生Release构建通过；两次匿名网页契约实测及脱敏夹具已保存，桌面交互与跨平台仍待验收，见[记录](docs/validation/tag-types-2026-10-12.md)。M2-03／M2-10保持部分完成。

2026-10-12 接续：M2-03帖子页／原始来源链接已接入，Rust按当前有效真实图片标识和分级构造／复核地址，点击后交给系统浏览器；来源缺失或非法保持不可用，离线样本禁用。API／网页两次匿名实测返回同一source。190项Rust、13项相关前端、类型检查、严格Clippy与构建通过；浏览器实际打开及可见桌面交互未验收，详见[记录](docs/validation/links-2026-10-12.md)。M2-03保持部分完成。

2026-10-12 接续：yande.re文件变体元数据已接入，查看页可展开预览正文／Sample／JPEG／原文件的声明尺寸、格式和大小；正文尺寸不使用站点缩略图显示尺寸，缺失字段保留未知。API／网页共用解析，不传变体URL、不改变高清加载或下载能力。186项Rust、57项前端、6项性能脚本及严格检查通过；KDE复验WebView为hidden，三图已加载但未发布显示，交互验收待可见窗口，见[记录](docs/validation/variants-2026-10-12.md)。M1-01／M2-03保持部分完成，来源链接、画师类型、高清查看／下载与双站／跨平台仍待验。


2026-10-12 接续：收藏／图片查看历史重开已接入yande.re按ID网页读取，沿用API／网页／自动偏好并显示实际路径；有限一次回退、精确身份和当前分级复核，正常空结果保留原记录。183项Rust、57项前端、6项性能脚本及严格检查通过，KDE真实双路径／CDN解码、网页收藏／历史入口与分级隐藏通过，见[验证](docs/validation/lookup-webpage-2026-10-12.md)。真实API失败回退仅模拟，完整详情、Konachan、AppImage与跨平台仍缺，M2-03／M2-10／M3-01保持部分完成。


2026-10-11 接续：yande.re API标签前缀补全已接入：至少两个字符、300毫秒防抖、最多八项，支持上下键／Enter／Esc与排除标签；选择只改草稿，提交沿用当前分级及范围。独立代次取消迟到响应；候选显示真实类型与全站数量，未知类型保留，离线只补全样本。部署实测使用name=前缀*，name_pattern被忽略、name字面查询是包含匹配。179项Rust、57项前端、6项性能脚本与KDE离线／真实API补全通过，见[验证](docs/validation/tag-completion-2026-10-11.md)。网页补全、独立标签页、Konachan与跨平台仍待验，M2-02／05保持部分完成。

2026-10-11 接续：yande.re 站点比例范围已接入：0.01～100、最多三位小数，按宽÷高四舍五入到三位小数筛选；支持单边／闭区间／相等，比例／尺寸／总分／标签一起应用，非法输入保留原查询。分页、保存搜索／历史／首页和启动保留条件；精确宽高比排序的校验与升序禁用保持原有规则。174项Rust、50项前端、6项性能脚本及KDE保存／独立恢复、真实API／网页查询和预览解码通过，见[验证](docs/validation/aspect-range-2026-10-11.md)。站点规则已实测；精确比例范围、标签补全、Konachan及跨平台仍缺，M2-02保持部分完成。

2026-10-11 接续：yande.re 宽高范围筛选已接入：支持单边、闭区间与等值，尺寸／标签／总分一起应用，非法输入保留原查询；限定正尺寸并排除flash。分页、保存搜索／历史／首页和启动保留条件。170项Rust、46项前端、6项性能脚本及KDE保存／独立恢复、真实API／网页查询与预览解码通过；API首轮预览失败后两次独立复验（含新缓存）通过，原因未定并保留记录，见[验证](docs/validation/dimensions-2026-10-11.md)。比例筛选、标签补全、Konachan及跨平台仍待完成，M2-02保持部分完成。

2026-10-11 接续：yande.re 总分范围已接入：最低／最高可留空，支持闭区间与相等值，标签和范围一起应用；非法输入保留原查询，真实越界结果报错。分页、保存搜索／历史／首页和启动保留范围，与个人评分分开。167项Rust、42项前端、6项性能脚本及KDE保存／独立恢复／真实API和网页范围查询与预览解码通过，见[验证](docs/validation/score-range-2026-10-11.md)。尺寸／比例筛选、标签补全、Konachan与跨平台仍缺，M2-02保持部分完成。

yande.re 已支持宽高比从大到小（宽÷高），正宽高且排除flash标签，分页／保存／启动保留排序。API／网页升序补读出现实际比例逆序，因此升序选项禁用，Rust请求前拒绝；不重排页面掩盖源站问题。164项Rust及KDE最终降序保存／独立恢复／两路径读取和解码通过，见[验证](docs/validation/ratio-2026-10-11.md)。升序、精确时间、双站及跨平台仍待完成。

yande.re 已支持像素面积大到小／小到大，按真实宽×高排序并贯穿保存／恢复链路。面积范围明确为正宽高、排除flash标签：源站存在null／负尺寸及Flash下载占位图，不能当作可用壁纸预览。KDE保存／独立恢复、真实API／网页两页和预览解码通过，见[验证](docs/validation/area-2026-10-11.md)；宽高比、Konachan及跨平台仍待完成。

yande.re 已支持总分高到低／低到高，使用实测的`order:score`／`order:score_asc`；排序贯穿分页、标签、保存搜索／历史／首页和启动恢复。总分与个人评分分开，真实结果校验方向且允许同分。KDE保存／独立恢复、真实API／网页前两页与预览解码通过，见[验证](docs/validation/score-2026-10-11.md)。同分可能导致跨页重复或漏项，去重不保证全站稳定快照。

yande.re 可选择“新到旧（站点默认）／旧到新（图片ID）”。升序使用实测的`order:id`，真实结果顺序不符会报错；排序贯穿分页、标签查询、保存搜索、历史和重启恢复。离线只对已有样本排序。KDE保存／独立恢复及真实API／网页两页和预览解码通过，见[验证](docs/validation/order-2026-10-11.md)；网页结果、默认两路径差异及验证边界以记录为准。

收藏／历史图片查看页可点击有效标签返回主网格检索：按图片站点从第一页查询，保留当前分级、数据模式和连接偏好。仅开放已验证的yande.re单标签；等待本地写入回执，失败暂停跳转。39项前端及KDE跨站身份／失败恢复验证通过，见[记录](docs/validation/saved-tag-search-2026-10-11.md)。

查看收藏／历史图片后，返回管理页会自动重读：收藏保持当前筛选和页码，历史回到第一页显示最新顺序；恢复对应查看按钮焦点，已移除记录则聚焦刷新。关闭或Esc等待已发起的本地写入回执，失败保留错误并允许重试。KDE延迟写入／单次模拟失败恢复与既有重开回归已通过，见[验证](docs/validation/saved-reconcile-2026-10-11.md)。

本地收藏与图片查看历史可逐项“查看图片”：yande.re实时模式按ID沿用API／网页／自动连接偏好重新读取并执行当前全局分级，离线模式仅重放已有样本；复用预览查看页，关闭返回原按钮。取消、缺图或未验证站点不删除原记录。KDE首轮／独立重启和真实API→CDN预览解码已通过，见[验证记录](docs/validation/saved-reopen-2026-10-11.md)。Konachan、收藏缩略图网格和完整详情仍待完成。

图片网格已支持逐图键盘导航：方向键移动、Home／End到行首尾、Ctrl或Command加Home／End到当前列表首尾、PageUp／PageDown翻屏。仅一个图片Tab入口，离屏目标滚入虚拟窗口后聚焦；查看返回保留焦点与锚点。帮助页可查快捷键，KDE千条网格验证见[记录](docs/validation/grid-keyboard-2026-10-11.md)；实体键盘／屏幕阅读器及跨平台仍待验。

本地收藏版本1 JSON导入已接入：选择文件后先审阅总数／已有／新增，再确认合并；只增加缺失收藏，已有元数据和顺序保留，失败整批回滚。最多5000条／16MiB，合并后也不超5000条，不触发源站写回。KDE文件读取／合并／独立重启已验证，系统文件选择门户与跨平台待实测，见[导入验证](docs/validation/favorite-import-2026-10-11.md)。

本地收藏可导出版本1 JSON：管理页“导出两站全部本地收藏”包含分级／标签隐藏项，最多5000条／16MiB，保存到应用数据目录 `collection-exports` 并显示完整路径。仅含公开元数据与标签，不含账号、历史、下载或图片文件；已有导出保留，清缓存不删除。自选导出目录和完整备份仍待做，见[格式说明](docs/LOCAL_FAVORITES_FORMAT.md)和[验证记录](docs/validation/favorite-export-2026-10-11.md)。

图片查看历史已接入：仅查看页预览成功解码后记录，两站合计保留最近200张，去重提升，按站点／当前分级每页20条查看元数据，支持确认后清空全部记录。清缓存保留历史，清空不删收藏、查询或图片文件；记录可逐项重开，返回自动重读最新顺序，见[历史验证](docs/validation/view-history-2026-10-11.md)和上述后续记录。

查询历史已接入：保留最近100个不同的成功结构化查询，每页20条，重复查询移到最前；可从第一页重新应用并沿用当前全局分级。确认后可清空历史，最近查询、首页、收藏和文件保留，后续成功加载（含启动恢复）会再次记录。查询历史本身不包含图片；收藏／图片查看历史单图重开见上述验证，缩略图管理网格仍待完成。查询历史验证见[记录](docs/validation/search-history-2026-10-11.md)。

轻量跨平台壁纸应用，计划采用 Tauri 2 + Rust，面向 Linux KDE／GNOME（Wayland、x86_64、AppImage）与 Apple Silicon macOS 26+。

当前已完成 M0-04 最小 Tauri／Svelte 原型，并推进 M0-03 双路径连接：支持离线契约重放、yande.re API／网页匿名列表与受控预览、API 优先的有限回退。Linux KDE WebView 的三条链路已验证，Linux 原生 Release 可执行文件已生成；尚未完成 AppImage、GNOME 或 Mac 包与实机验收。

2026-10-11 按用户要求，Linux 首版交付由 Flatpak 改为 AppImage。现有原生可执行文件还不是 AppImage；早期验证文档中的 Flatpak 指当时目标，当前架构与验收以本 README 和 TODO 为准。

## 开发资料

- [开发 Todo 与推进安排](TODO.md)
- [应用架构与 AppImage 交付设计](docs/ARCHITECTURE.md)
- [参考报告需求对照](REFERENCE_REQUIREMENTS.md)
- [源站接入与账号同步审视](SOURCE_ADAPTER_REVIEW.md)
- [开发环境与依赖基准](docs/DEVELOPMENT_BASELINE.md)
- [Git 上传与 CI 进度记录](docs/GIT_PROGRESS.md)
- [M0 原型验证记录](docs/validation/m0-prototype-2026-10-10.md)
- [API／网页双路径验证](docs/validation/dual-path-2026-10-10.md)
- [账号身份／个人评分模拟与写回测试方案](docs/validation/auth-simulation-2026-10-10.md)
- [虚拟网格原型验证](docs/validation/virtual-grid-2026-10-10.md)
- [显示设置持久化与密度／主题验证](docs/validation/display-settings-2026-10-11.md)
- [SQLite 存储与分级持久化验证](docs/validation/storage-2026-10-10.md)
- [结构化查询与能力校验](docs/validation/query-contract-2026-10-10.md)
- [基础标签搜索与双路径空结果验证](docs/validation/tag-search-2026-10-11.md)
- [分页去重、失败重试与乱序隔离验证](docs/validation/pagination-2026-10-11.md)
- [最近查询保存与重启恢复验证](docs/validation/query-restore-2026-10-11.md)
- [虚拟网格键盘导航验证](docs/validation/grid-keyboard-2026-10-11.md)
- [预览适应窗口、缩放和平移验证](docs/validation/viewer-2026-10-11.md)
- [命名保存搜索、固定入口与恢复验证](docs/validation/saved-search-2026-10-11.md)
- [首页默认搜索、取消与删除回退验证](docs/validation/home-search-2026-10-11.md)
- [本地收藏、标签分页与重启恢复验证](docs/validation/local-favorites-2026-10-11.md)
- [本地收藏批量取消与管理分页验证](docs/validation/favorite-batch-2026-10-11.md)
- [有界查询历史验证](docs/validation/search-history-2026-10-11.md)
- [图片查看历史、分页与清理验证](docs/validation/view-history-2026-10-11.md)
- [本地收藏版本化导出验证](docs/validation/favorite-export-2026-10-11.md)
- [本地收藏导入合并验证](docs/validation/favorite-import-2026-10-11.md)
- [本地收藏导出格式v1](docs/LOCAL_FAVORITES_FORMAT.md)
- [有界预览内存缓存验证](docs/validation/preview-cache-2026-10-11.md)
- [逐预览取消与生命周期验证](docs/validation/preview-cancellation-2026-10-11.md)
- [可见预览优先调度验证](docs/validation/preview-priority-2026-10-11.md)
- [有界加载解码与分批显示验证](docs/validation/preview-decode-2026-10-11.md)
- [跨资源标识预览去重验证](docs/validation/preview-dedup-2026-10-11.md)
- [有界磁盘预览缓存与清理验证](docs/validation/preview-disk-2026-10-11.md)
- [GUI 参考](reference/UIrefer.jpg)
- [新增截图与分析](reference/README.md)
- [界面对齐与功能差距](docs/UI_ALIGNMENT.md)
- [旧应用复核报告](reference/Yande_LCH_APPX_复核报告.txt)

近期目标为本机搜索／热门、本地收藏、源站账号收藏与评分读取／写回，再补下载；直接设置壁纸暂缓。长期双站与跨平台目标保留。应用配置与历史保存在本地，优先验证图片浏览性能。

按 Todo 的 M0 至 M5 分阶段开展工作。Konachan 接入、源站账号契约和两端性能仍需实际验证；仓库初始化不代表已完成应用开发。

## 当前可执行命令

使用 Node 26.11.1、npm 12.2.0、Python 3、项目 Rust 1.99.0。依赖由 npm／Cargo 锁文件固定：

```bash
npm_config_cache="$PWD/.tools/npm-cache" npm ci --ignore-scripts --no-audit --no-fund
bash scripts/setup-rust.sh
npm run env:baseline
python3 scripts/collect_environment.py --display
npm run check
npm run test:grid
npm run test:search
npm run test:completion
npm run test:saved-search
npm run test:pagination
npm run test:preview
npm run test:viewer
npm run test:performance
npm run test:validation
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run tauri -- dev
npm run tauri -- build --no-bundle -- --locked --offline
```

`setup-rust.sh` 下载并校验官方安装器，只安装到项目 `.tools`，不修改 shell 配置；已有本项目工具链时无需重复安装。干净环境先执行 `npm run rust -- fetch --locked --manifest-path src-tauri/Cargo.toml`，再运行上述离线测试。原生系统库要求见开发基准，不自动安装或升级宿主依赖。

可见 WebView 冒烟／性能采样前先执行 `python3 scripts/check_desktop.py`：0 表示已确认未锁屏（仍需验证窗口实际可见），2 表示锁屏，3 表示桌面状态未知。性能采样器已自动执行该检查；不得把锁屏下 hidden／未发布帧判为应用渲染失败。真实缓存验证独立于可见渲染：先以 `--features smoke-test` 构建，再运行 `python3 scripts/measure_preview_cache.py --output .tools/runtime/<全新测试目录>`；仅测试两个 Safe 图片的预览，不验证原图或下载，也不写日常数据。具体命令与边界见[缓存记录](docs/validation/preview-cache-live-2026-10-12.md)。

`npm run dev` 仅启动前端开发服务器，浏览器不直接访问源站；完整链路请使用 `npm run tauri -- dev`。原型默认离线，新数据库分级 All，分级选择即时生效并由 Rust SQLite 保存、重启恢复；实时数据需在右上设置面板切换“数据”选项。“连接方式”可选择自动（API 优先）、API、网页读取，并显示实际路径。列表已使用虚拟网格，只挂载可见行与少量预留，支持滚动和缩放锚点。点击图片可查看低分辨率预览／元数据并在本页切换前后图，Esc 返回保留位置；还不是原图详情。设置支持图片信息开关、紧凑／标准／宽松网格和系统／浅色／深色主题，即时生效并由 SQLite 保存、重启恢复；调整密度保留首行图片锚点和行内比例。基础标签搜索已开放，标签补全、热门、账号、源站收藏、下载与壁纸尚未接入，相关入口禁用／标明待接入。完整存储接口、普通浏览流畅度与资源预算仍在 M1 验证；120 Hz不强求且不作为优先级或验收门槛。

自动模式仅在 API 受限／接口不可用／契约失效且网页能力已验证时尝试一次网页回退，不因空结果、断网、限流或身份错误切换。网页仅解析 DOM 和内嵌 JSON，不执行脚本；同一查询后续页固定读取路径，切换连接方式从第一页开始。当前验证 yande.re 列表及基础标签搜索网页；Konachan 正常网页契约仍未通过。

图片查看支持适应窗口、1～4倍缩放（相对适应窗口）、滚轮／+ − 缩放、放大后拖动／Shift＋方向键平移，按0归中适应。平移受图片边界约束，切图重置，窗口变化重新约束位置；缩放复用同一个受控预览及租约，不申请原图，放大不增加清晰度。低分辨率预览与原图尺寸元数据分开理解；sample／原图、来源和类型信息仍待M2-03。

yande.re搜索框支持最多两项包含／排除标签，以空格分隔，例如`landscape -genshin_impact`；Enter提交，清空提交返回无用户标签列表并保留排序与其明确范围。查看页标签可点击检索，分级始终沿用独立选择，输入不接受`rating:`等元标签／通配符。离线只精确匹配三条夹具，不模拟源站别名或全站查询。总分最低／最高在独立输入框填写，与标签一起提交，留空为不限；不接受在标签框注入score元标签。宽高范围在像素输入框设置，与标签／总分一起提交；有尺寸条件时限正尺寸、排除flash。站点比例按三位小数输入与筛选，与其他条件一起提交；标签补全、更多组合、精确比例范围、宽高比升序和Konachan搜索仍待接入；空结果网页已与公共登录弹窗／真正登录页区分。

同一查询按站点与图片 ID 隐藏页内及已访问前页的重复图片，保持源站顺序；全重复页有独立提示，仍可在下一页可用时继续。分页失败后“下一页”禁用，可用“刷新”重试当前页或返回前页；查询最多 1000 页，到上限提示缩小搜索范围。返回／刷新成功后重建该页及后续页的身份记录，不保留旧预览标识；新查询、分级／站点／读取方式切换重置记录。去重不能补回源站动态分页的漏项；最近查询恢复见下文。

最近成功查询现已通过结构化 SearchSpec 保存到本机 SQLite；重启恢复站点与包含／排除标签，从第一页开始并沿用当前全局分级，数据模式仍默认离线。有效空结果也保存；未提交草稿、非法条件、失败及迟到响应不覆盖旧查询。设置恢复失败时暂停自动查询保存并提示，保留原记录；保存失败单独提示。

工具栏“保存搜索”可命名保存当前已应用查询，最多20条；支持重命名、用当前查询更新、移除、上移／下移及重启恢复。条目按保存顺序显示为可横向滚动的固定入口；点击从第一页执行，保留当前全局分级、数据模式和连接偏好，不自动切换实时网络。名称1～60字符、同名拒绝；移除只删除查询定义，不删除图片或收藏。可指定唯一首页或取消，启动首页优先于最近查询；删除首页后回退最近查询，全局分级优先。SQLite迁移校验旧记录，损坏时保留并报错。当前允许已验证的最新列表／标签／总分／宽高及站点三位小数比例范围查询和yande.re图片ID升序、总分升降序、正宽高且排除flash的面积升降序与宽高比降序；宽高比升序、发现条件与完整备份导出仍待做。

查看页可添加或取消“本地收藏”，仅保存已读取图片的元数据与标签，不产生源站写入。工具栏独立入口按站点和当前全局分级管理，每页24条、最多浏览1000页，支持单个精确标签过滤与取消；标签大小写／字面值精确匹配，不模拟别名或组合搜索。可逐项选择或选择当前页，批量取消先审阅站点、数量和图片ID再确认；翻页／换筛选清空选择，不扩展到隐藏项或其他页，保留元数据、文件与源站收藏。操作成功回执后更新状态，切图后的迟到状态不覆盖当前图片。重启恢复记录，清预览缓存不删除收藏；当前管理页展示元数据并支持逐项重开预览，缩略图管理网格仍待M3-01；查看返回后自动重读当前筛选页。

预览正文使用进程内 LRU，暂定上限 16 MiB／128 条；磁盘正文暂定 128 MiB／1024 条，可跨重启复用。同一已验证预览 URL 可跨查询复用，旧查询资源标识仍会失效。这些上限只覆盖压缩正文，不能作为 WebView 解码内存、缓存索引或整个进程树预算；实际性能预算仍待 M1 验证。

磁盘缓存由 Rust 专用线程管理，位于 Tauri 应用缓存目录的 `previews-v1`，与业务数据库目录分离。临时文件写完后重命名，读取检查长度／JPEG 前缀／SHA-256；损坏或缺失按缓存未命中处理。缓存不可用时继续使用内存／网络。设置面板“清除预览缓存”撤销旧租约并重新读取第一页，只清理预览缓存，保留设置与业务文件；失败会显示提示。目录、恢复及验证边界见磁盘缓存记录。

预览卡片挂载时申请独立资源租约，离屏卸载时释放，Rust 会取消该租约的等待或传输并回收额度；重新进入网格时可申请新租约、复用缓存。快速往返滚动或 IPC 迟到时，旧卡片清理只释放自己的租约。WebView 已解码图片的内存释放仍需性能实测。

预览网络调度优先放行排队中的可见项，最多 4 个并发；新预取只在活动预取少于 1 个时进入，滚动后动态更新优先级。已经开始的传输保留，离屏卸载仍会取消。

不同资源标识引用同一已验证预览 URL 时，共用串行读取与正文缓存，避免同时重复下载；共享请求按仍有效的可见需求调整优先级。取消等待者不影响其他挂载；当前传输发起者取消时停止传输，其余等待者可重新读取，不产生脱离租约的后台任务。

前端共享队列同时控制最多 4 个加载／解码任务，等待期间不申请资源租约。图片解码完成后每帧最多显示 2 张，始终使用同一个图片元素。离屏取消立即释放租约，尚未返回的原生解码仍计入活动额度；尺寸匹配预览、慢网／下载竞争与性能预算仍待验证。

本机 NVIDIA／Wayland 默认运行曾报 GBM 缓冲创建失败，已验证的临时启动方式为：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 npm run tauri -- dev
# 或运行本机原生 Release 产物
WEBKIT_DISABLE_DMABUF_RENDERER=1 .tools/target/release/anime-wallpaper
```

此变量仅作用于启动进程，未改变系统驱动或全局配置；不能据此宣称 GPU 加速或性能验收通过。受控预览仅允许已验证的 yande.re JPEG 预览路径，禁止重定向、任意 URL 和本地文件路径。Konachan 本次 Rust API／网页请求均为 403，并显示访问受限错误。

Linux 离线性能场景使用专门的 Release 测试构建（生产构建不包含测量 IPC／脚本）：

```bash
npm run build
npm run rust -- build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
kscreen-doctor -o
# 用当前实际刷新率替换 160；output 必须是全新专属目录。
python3 scripts/measure_performance.py --output .tools/runtime/performance-run --refresh-hz 160
```

运行约 20 秒，自动完成千条离线 SVG 网格的静止、下滚、上滚、稳定阶段；`report.json` 保存 rAF 原始时间戳、p95／p99、按显示模式估算的缺失回调和每 200ms 的进程树 CPU／RSS／PSS，`runtime/` 保存隔离的应用数据，`webview.log` 保存本地测试日志。rAF 不等于实际呈现帧，RSS 求和含共享页，短命进程／瞬时峰值可能漏采。场景不覆盖 JPEG、源站网络、预览磁盘冷热缓存或下载竞争，不能据此冻结完整性能预算；完整边界见 [性能基线记录](docs/validation/performance-2026-10-11.md)。测量期间保持窗口可见；隐藏时报告失败，不改变桌面刷新率。

GitHub Actions 配置了 Linux／macOS 的类型检查、离线测试和原生 Release 构建；已由首次进度上传触发，结果见 [Git 进度记录](docs/GIT_PROGRESS.md)。AppImage 的隔离构建基线、打包工具及兼容性尚待 M0-02／M0-05 验证，GNOME 和 Mac 基准待实机补齐，详见架构与验证记录。
