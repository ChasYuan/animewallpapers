# 开发日志

整理日期：2026-10-12。本文件记录**做过什么、当时如何验证、决定如何变化**；当前任务与下一步只看[TODO](../TODO.md)，契约看[源站审视](../SOURCE_ADAPTER_REVIEW.md)，完整方法／命令／结果查[验证索引](validation/README.md)。以下根据已有报告与[整理前快照](history/README.md)汇总，不是本轮重新运行的结果。同日按工作领域归组，不推断未记录的精确时序。

## 2026-10-12：本地提交与GitHub上传

- 用户授权提交／推送全部本地修改；本地d4f78df包含109文件，GitHub插件以真实远端父提交创建67ea64e并非强制更新codex/prototype-progress。相对远端的181路径变化同时涵盖此前本地搜索／收藏提交。
- 两端树90f8e03bd79fdc67fabfa1db84037c5437e4a159一致，提交SHA／父历史不同；本地原提交保留，CLI无凭据，未强推／重写／合并main／公开发行。独立文档提交补充同步记录，具体事实与后续Git接续见[Git记录](GIT_PROGRESS.md)。
- 本轮重新运行类型、全部前端与验证／性能脚本、216项Rust、fmt／严格clippy和普通Linux Release，均通过；源站／GUI／平台验收未提升。忽略的工具、运行数据、试用包不上传。

## 2026-10-12：四层分工复查与开发入口精简

- 对照用户询问重新检查四层入口：README导航、TODO当前任务／验收、验证索引找证据、开发日志记经过已落实；8份原文快照与日期验证资料保留。
- 发现TODO状态标题不统一、“下一轮起点”的两组阶段／工作表有重复；统一39项任务状态，保留ID／复选框／已有产物与剩余验收，外部阻碍单独维护。
- 精简起点为工作顺序与一张热门任务卡，标明复用源码、契约缺口、实现交付、验证范围和补验边界；阶段与长期平台退出条件仍保留在原第5节。
- README明确每轮先读下一任务卡，按需查证据／经过及专项文档；结束时更新当前摘要和任务卡，报告／索引／日志各写各自内容。只整理文档，没有启动热门开发，复查结果追加在原整理报告。

## 2026-10-12：文档整理与接续

- 明确文档职责：README导航／命令，TODO当前任务／依赖／验收，需求对照范围，源站审视当前采用的契约，验证索引证据，开发日志经过，Git记录提交／CI，开发基准环境／数据恢复。
- 补齐开发日志、历史索引与文档静态检查记录；保留全部M0–M5任务ID、R01–R25需求ID、原日期报告及JSON。整理前8份入口全文保留为文本快照，不再把逐轮经过堆进TODO和README。
- 将已有搜索／补全／本地数据与未开放的热门／账号／下载区分；阶段试用、隐藏WebView、模拟、真实匿名请求、原生构建和平台验收分别表述。
- 下一重点仍为M0-03／M2-06热门契约；可见桌面复验、Konachan会话候选与只读账号准备分别记录前置，桌面／单站受阻时继续独立工作。
- 本轮只读核对本地Git、脚本／锁／配置及文档；保留原有代码与未提交资料，没有新增应用、联网、登录或平台验证。实际文档检查见[整理报告](validation/documentation-2026-10-12.md)。

## 2026-10-12：元数据、读取路径、缓存与试用

| 工作／任务 | 已有产物与当轮证据 | 当轮限制及后续关系 |
| --- | --- | --- |
| 按ID网页重开；M2-03／10、M3-01 | [lookup-webpage](validation/lookup-webpage-2026-10-12.md)：收藏／历史沿用API／网页／自动偏好；精确身份与分级、正常空结果、KDE重启及双路径CDN读取 | 真实API故障回退仅模拟；不是完整详情，缺图保留本地记录 |
| 文件变体；M1-01／M2-03 | [variants](validation/variants-2026-10-12.md)：共用元数据解析、声明尺寸／字节／格式与前端展开 | 元数据不证明高清正文；该轮hidden阻碍可见交互 |
| 帖子／来源链接；M2-03 | [links](validation/links-2026-10-12.md)：Rust构造／复核外部URL，公开source实测 | 系统浏览器实际打开未验；来源不是画师身份 |
| 标签类型与API v2；M2-03／10 | [tag-types](validation/tag-types-2026-10-12.md)、[api-v2](validation/api-v2-2026-10-12.md)：网页类型及v2＋include_tags同响应映射，一般／画师／作品／角色，未知保留 | 网页类型轮次的API未知后来由v2补齐；可见展示未验，不改历史报告 |
| 网页补全及有限回退；M2-02／10 | [tag-webpage](validation/tag-webpage-2026-10-12.md)、[tag-fallback](validation/tag-fallback-2026-10-12.md)：普通／Unicode／空候选，一次回退与8秒共预算 | 最新键盘／可见补全待验；真实故障恢复不能由模拟替代 |
| 桌面诊断／真实IPC；M2-02／03／10 | [desktop-metadata](validation/desktop-metadata-2026-10-12.md)：三种偏好元数据、9次补全、6次CDN decode | 可见场景失败；原生show／聚焦成功不证明窗口可见，后续发现锁屏 |
| 真实预览冷／热／重启；M1-03／05 | [preview-cache-live](validation/preview-cache-live-2026-10-12.md)：只读检查为locked，两进程8次JPEG decode；2冷CDN／4内存／2磁盘，2项40021字节摘要一致 | hidden验证，不证明可见滚动或完整预算；新增桌面前置检查与测量工具 |
| 下载写盘核心；M3-02／03 | [download-writer](validation/download-writer-2026-10-12.md)：2线程、分块背压、不覆盖提交、取消／清理与未知回执；12项新增、216项完整Rust及正常Release通过 | Sample正文连接／TLS超时；网络、目录、持久任务、UI尚缺。M3保持未勾选 |
| 名称／图标及本机快照；M2-09／M5-05／06 | [trial](validation/trial-2026-10-12.md)：animewallpapers、yande.re favicon／ISC，20项相关前端／类型／普通Release；专属数据目录和启动锁 | 216项Rust属于前一写盘轮次；快照不是AppImage，可见名称／交互待验，未公开发布 |

当日范围决定：搜索→热门→账号收藏读取→同步→下载；壁纸暂缓，本机KDE原生试用优先，AppImage跨发行版／GNOME／Mac后移。Konachan浏览器人工验证可访问是用户报告，应用复用尚未实测。依据：[原TODO开头](history/2026-10-12/TODO.md.txt)、[试用报告](validation/trial-2026-10-12.md)；当前取舍见[需求对照](../REFERENCE_REQUIREMENTS.md)。

## 2026-10-11：预览、搜索与本地数据

| 工作／任务 | 证据入口 | 当轮结果与限制 |
| --- | --- | --- |
| 预览管线；M1-03／04 | [内存](validation/preview-cache-2026-10-11.md)、[租约取消](validation/preview-cancellation-2026-10-11.md)、[优先级](validation/preview-priority-2026-10-11.md)、[解码](validation/preview-decode-2026-10-11.md)、[去重](validation/preview-dedup-2026-10-11.md)、[磁盘](validation/preview-disk-2026-10-11.md) | 有界缓存／队列、离屏释放、可见优先、分帧发布及业务清理保护；真实JPEG重启命中在12日另验 |
| 普通性能基线；M1-05 | [performance](validation/performance-2026-10-11.md) | 4K160Hz／150%缩放、离线SVG Release及进程树；rAF约16–18ms，非实际呈现，预算未冻结 |
| 搜索及恢复；M2-01／02／08 | [标签](validation/tag-search-2026-10-11.md)、[分页](validation/pagination-2026-10-11.md)、[查询恢复](validation/query-restore-2026-10-11.md)、[保存规则](validation/saved-search-2026-10-11.md)、[首页](validation/home-search-2026-10-11.md) | 双路径基础搜索、去重／失败／空页、命名规则与启动恢复；动态分页去重不保证无漏项，启动仍离线 |
| 查看与输入；M2-03／09 | [viewer](validation/viewer-2026-10-11.md)、[display-settings](validation/display-settings-2026-10-11.md)、[grid-keyboard](validation/grid-keyboard-2026-10-11.md) | 低分辨率适应／缩放／平移、主题密度持久化、逐图导航／焦点；合成事件不代替实体输入、完整高DPI与无障碍 |
| 本地收藏；M1-02／M3-01／05 | [基础](validation/local-favorites-2026-10-11.md)、[批量](validation/favorite-batch-2026-10-11.md)、[导出](validation/favorite-export-2026-10-11.md)、[导入](validation/favorite-import-2026-10-11.md) | 有界分页、当前页审阅取消、v1快照／审阅合并、事务失败与重启恢复；不写源站，不是完整业务备份，自选目录／原生选择待验 |
| 历史与按ID重开；M2-01／03、M3-01 | [查询历史](validation/search-history-2026-10-11.md)、[查看历史](validation/view-history-2026-10-11.md)、[重开](validation/saved-reopen-2026-10-11.md)、[写入协调](validation/saved-reconcile-2026-10-11.md)、[跨入口标签](validation/saved-tag-search-2026-10-11.md) | 有界成功历史、逐项API重开、关闭／跳转等待写入、失败留页与返回重读；网页按ID在12日补齐，缺图不删记录 |
| 排序；M2-04 | [ID](validation/order-2026-10-11.md)、[总分](validation/score-2026-10-11.md)、[面积](validation/area-2026-10-11.md)、[比例](validation/ratio-2026-10-11.md) | ID升序、总分／面积双向、比例降序；比例升序有真实逆序反例已禁用。Safe短分页证据不推广为全站完整扫描 |
| 筛选及API补全；M2-02 | [总分范围](validation/score-range-2026-10-11.md)、[宽高](validation/dimensions-2026-10-11.md)、[比例范围](validation/aspect-range-2026-10-11.md)、[补全](validation/tag-completion-2026-10-11.md) | 范围保存／恢复、三位站点比例、前缀8候选；宽高首轮预览失败及后续复验均保留。name_pattern被忽略，不按旧文档推断精确匹配 |

当日决定：Linux包由Flatpak改为AppImage；120Hz取消强制／优先要求，保留普通响应、有界资源与稳定性。依据：[display-settings](validation/display-settings-2026-10-11.md)、[原TODO](history/2026-10-12/TODO.md.txt)。旧报告中Flatpak／高刷缺项按当时目标阅读，不能重新加入当前前置。

## 2026-10-10：最小工程与基础契约

- 建立Tauri／Svelte／Rust、项目专属Rust工具链／锁、原生Linux Release、受控预览IPC及离线夹具；yande.re真实匿名基础链路与KDE WebView有证据。最小工程M0-04完成；包／其他桌面／Mac未完成。见[原型](validation/m0-prototype-2026-10-10.md)。
- 列表API／网页共用模型、一次回退与错误页／分页校验；yande.re双路径通过，Konachan各403。见[dual-path](validation/dual-path-2026-10-10.md)。
- Post／SearchSpec／分级／错误原型、SQLite设置与迁移、虚拟网格原型分别建立。见[query-contract](validation/query-contract-2026-10-10.md)、[storage](validation/storage-2026-10-10.md)、[virtual-grid](validation/virtual-grid-2026-10-10.md)。
- 稳定身份／会话代次／账号绑定个人评分9项模拟及真实写回恢复方案；没有真实登录／集合读写。见[auth-simulation](validation/auth-simulation-2026-10-10.md)。
- 首次上传60dbaa0的事实、树核对与当时Actions状态只见[Git记录](GIT_PROGRESS.md)。后续1d6aa80／1de0fa8为已有本地提交，本轮未fetch或查询远端。

## 后续如何记录

新轮次置于上方，以“日期＋任务ID＋具体行为”命名，写简短结果、证据链接与未验边界；不要复制全套命令或整段TODO。检查数字注明轮次，不累计模拟／真实／平台通过次数来宣称整体完成。范围变化更新需求对照，部署变化更新源站审视，当前任务更新TODO，Git／CI操作更新Git记录。
