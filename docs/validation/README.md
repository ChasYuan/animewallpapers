# 验证记录索引

整理基准：2026-10-12。这里负责**找证据与解释证据边界**，当前任务和下一步以[TODO](../../TODO.md)为准，经过见[开发日志](../DEVELOPMENT_LOG.md)，源站当前能力见[源站审视](../../SOURCE_ADAPTER_REVIEW.md)。带日期报告保留当时原文，“待做”可能被后续报告补齐，不能直接当作当前状态。

## 如何使用

1. 从TODO任务ID定位下表，读相关报告的日期、环境、方法、限制；需要部署契约时再看对应JSON／脱敏夹具。
2. 离线测试证明指定逻辑；模拟故障不等于真实站点故障；真实匿名HTTP不等于账号登录；Rust→IPC／hidden decode不等于可见交互；KDE合成事件不等于实体输入。
3. 原生Release构建不等于安装包／实机验收；rAF与少量解码不等于完整呈现性能；单站／单平台通过不能补齐另一格。
4. 历史测试计数是当轮快照。最近完整Rust216项属于下载写盘轮次，20项相关前端属于名称／图标轮次。本次文档整理未重跑应用测试，当前KDE最近证据为锁屏。

## 最近结论与接续

| 能力 | 已有证据 | 尚需验证 |
| --- | --- | --- |
| 搜索浏览试用 | yande.re API／网页、预览、本地数据、原生快照 | 当前名称／元数据／网页补全可见交互、普通实体输入与真实性能 |
| 热门浏览 | 早期接口／响应线索 | 当前真实周期／时区／分页／分级契约及实现，为下一主线 |
| Konachan | 2026-10-10 API／HTML403；用户后续浏览器人工验证可访问 | 隔离人工验证、正常响应与Rust复用分别实验，未实现会话保存 |
| 账号收藏／同步 | 身份／会话9项模拟、初始表 | 真实认证、安全存储、只读集合与持久写回恢复，未开放 |
| 高清／下载 | 文件变体元数据、独立写盘核心 | 2026-10-12 files.yande.re Sample连接／TLS超时；传输、目录、任务、UI待接 |
| 平台／性能 | 本机原生构建，历史KDE专项、SVG及8次真实JPEG样本 | 预算未冻结；AppImage、GNOME、Mac后移，均无完整验收 |

## 工程环境与认证

| 报告（日期在文件名） | 任务ID | 证据类型 | 结论与限制 |
| --- | --- | --- | --- |
| [m0-prototype-2026-10-10](m0-prototype-2026-10-10.md) | M0-02／04／05 | 离线＋匿名请求＋KDE WebView＋原生构建 | 最小工程与受控图片链路通过；安装包／其他平台未验。 |
| [dual-path-2026-10-10](dual-path-2026-10-10.md) | M0-03／M2-10 | 真实匿名双路径＋KDE | yande.re列表双路径读取通过，Konachan两路径403；不覆盖账号。 |
| [query-contract-2026-10-10](query-contract-2026-10-10.md) | M1-01／M2-01／02 | 离线契约 | 结构化查询、分页／分级与错误边界；不是所有部署能力实测。 |
| [auth-simulation-2026-10-10](auth-simulation-2026-10-10.md) | M0-06／M4 | 9项身份／会话模拟 | 身份与账号隔离原型，含写回测试恢复方案；无真实登录或源站写入。 |
| [storage-2026-10-10](storage-2026-10-10.md) | M1-02 | SQLite离线＋KDE持久化 | 基础迁移／设置／分级恢复；后续迁移与业务见本地数据组。 |

## 预览管线与性能

| 报告（日期在文件名） | 任务ID | 证据类型 | 结论与限制 |
| --- | --- | --- | --- |
| [virtual-grid-2026-10-10](virtual-grid-2026-10-10.md) | M1-04／05 | 离线千条＋KDE | 可见窗口、占位／锚点原型；不是完整真实性能预算。 |
| [preview-cache-2026-10-11](preview-cache-2026-10-11.md) | M1-03 | 离线＋KDE | 内存缓存有界与清理；不代表重启磁盘缓存。 |
| [preview-disk-2026-10-11](preview-disk-2026-10-11.md) | M1-03 | 离线＋KDE | 磁盘缓存／摘要核验／清理与业务数据隔离；真实JPEG后补。 |
| [preview-cancellation-2026-10-11](preview-cancellation-2026-10-11.md) | M1-03 | 离线／KDE专项 | 租约释放、过期取消与背压；未覆盖下载／账号竞争。 |
| [preview-priority-2026-10-11](preview-priority-2026-10-11.md) | M1-03 | 离线／KDE专项 | 可见优先与预取限额；不代表完整网络预算冻结。 |
| [preview-decode-2026-10-11](preview-decode-2026-10-11.md) | M1-04 | 前端／KDE专项 | 加载／decode额度、分帧发布；实体输入与长期资源待验。 |
| [preview-dedup-2026-10-11](preview-dedup-2026-10-11.md) | M1-03 | 离线并发／取消模拟 | 不同资源标识共享同URL正文；本轮无新GUI或真实网络实测，也不能替代数据分页完整性。 |
| [performance-2026-10-11](performance-2026-10-11.md) | M1-05／M5-04 | Release离线SVG轨迹＋进程树 | 当时4K160Hz、1.5缩放；rAF约16–18ms，不等于真实呈现。120Hz要求之后已撤销，预算未冻结。 |
| [preview-cache-live-2026-10-12](preview-cache-live-2026-10-12.md) | M1-03／05 | 真实JPEG＋两进程hidden WebView | 8次decode：2冷CDN／4内存／2重启磁盘；2项40021字节摘要一致。KDE锁屏，无可见滚动性能结论。 |

## 查询搜索与标签

| 报告（日期在文件名） | 任务ID | 证据类型 | 结论与限制 |
| --- | --- | --- | --- |
| [tag-search-2026-10-11](tag-search-2026-10-11.md) | M2-01／02 | 离线＋真实双路径＋KDE | 基础标签／点击检索与正常空结果；后续组合／筛选另记。 |
| [pagination-2026-10-11](pagination-2026-10-11.md) | M2-01 | 前端／KDE模拟 | 分页去重、失败重试与全重复页；不能保证动态源站不漏项。 |
| [query-restore-2026-10-11](query-restore-2026-10-11.md) | M2-01 | SQLite／前端＋KDE恢复 | 最近成功查询与启动恢复；新条件由后续筛选报告补充。 |
| [saved-search-2026-10-11](saved-search-2026-10-11.md) | M2-08 | 离线＋KDE重启 | 命名规则CRUD／排序／固定入口与持久化；不是系统磁贴。 |
| [home-search-2026-10-11](home-search-2026-10-11.md) | M2-08 | KDE多进程重启 | 首页／取消／删除回退，全局分级优先；启动默认离线。 |
| [order-2026-10-11](order-2026-10-11.md) | M2-04 | 真实双路径两页＋KDE | 图片ID升序验证；不是精确投稿时间或Vote语义。 |
| [score-2026-10-11](score-2026-10-11.md) | M2-04 | 真实双路径两页＋KDE | 总分升降序；同分集合差异／跨页重复保留，不保证扫描完整。 |
| [area-2026-10-11](area-2026-10-11.md) | M2-04 | 真实双路径两方向两页＋KDE | 正尺寸／排除flash的像素面积排序；限定范围明确。 |
| [ratio-2026-10-11](ratio-2026-10-11.md) | M2-04 | 真实双路径＋反例＋KDE | 精确交叉乘积校验；最终只开放降序，升序真实逆序已禁用。 |
| [score-range-2026-10-11](score-range-2026-10-11.md) | M2-02 | 真实双路径＋KDE保存恢复 | 总分单边／闭区间／相等筛选；与个人评分分开。 |
| [dimensions-2026-10-11](dimensions-2026-10-11.md) | M2-02 | 真实双路径＋KDE复验 | 正尺寸宽高筛选；首轮预览失败及后续新缓存复验均保留，原因未定。 |
| [aspect-range-2026-10-11](aspect-range-2026-10-11.md) | M2-02 | 真实双路径＋KDE恢复 | 站点三位小数比例范围；不是无限精度筛选或升序已修复。 |
| [tag-completion-2026-10-11](tag-completion-2026-10-11.md) | M2-02／05 | API实测＋离线＋KDE | 前缀name=prefix*、8候选／防抖／键盘；独立标签页未做，网页由后续报告覆盖。 |
| [tag-webpage-2026-10-12](tag-webpage-2026-10-12.md) | M2-02／10 | 真实网页＋解析／前端检查 | 普通／Unicode／空候选契约；最新可见补全待验。 |
| [tag-fallback-2026-10-12](tag-fallback-2026-10-12.md) | M2-02／10 | 离线／前端／故障模拟＋构建 | 一次API→网页回退、8秒共预算；空结果／断网／限流等不回退，真实故障桌面闭环未验。 |

## 查看与本地数据

| 报告（日期在文件名） | 任务ID | 证据类型 | 结论与限制 |
| --- | --- | --- | --- |
| [viewer-2026-10-11](viewer-2026-10-11.md) | M2-03 | 前端＋KDE | 低分辨率预览适应／缩放／平移／前后图与返回；高清正文未接。 |
| [display-settings-2026-10-11](display-settings-2026-10-11.md) | M2-09 | 前端／SQLite＋KDE恢复 | 主题／密度／分级持久化与布局；高DPI／其他平台未全面验收。 |
| [grid-keyboard-2026-10-11](grid-keyboard-2026-10-11.md) | M2-09 | 前端＋KDE合成按键 | 有界网格逐图导航与焦点恢复；实体键盘／屏幕阅读器未验。 |
| [local-favorites-2026-10-11](local-favorites-2026-10-11.md) | M3-01 | SQLite＋KDE恢复 | 本地收藏增删／分页／精确标签／分级；不是账号收藏。 |
| [favorite-batch-2026-10-11](favorite-batch-2026-10-11.md) | M3-01 | 事务模拟＋KDE | 当前页选择／审阅／批量取消与失败回滚；不删除图片文件。 |
| [search-history-2026-10-11](search-history-2026-10-11.md) | M2-01／M3-01 | SQLite＋KDE恢复 | 100条成功查询历史、有界分页／重用／确认清理。 |
| [view-history-2026-10-11](view-history-2026-10-11.md) | M3-01 | SQLite＋KDE／模拟分页 | 成功预览decode记录、200图去重提升、分级与清理保护。 |
| [favorite-export-2026-10-11](favorite-export-2026-10-11.md) | M3-01 | 真实本地文件＋KDE恢复 | v1 JSON一致快照、不覆盖与上限；固定应用目录，不是完整备份。 |
| [favorite-import-2026-10-11](favorite-import-2026-10-11.md) | M3-01 | SQLite事务＋KDE合成文件 | 审阅后合并、摘要／数量复核、重复／故障恢复；原生选择门户未实测。 |
| [saved-reopen-2026-10-11](saved-reopen-2026-10-11.md) | M2-03／M3-01 | API／CDN＋KDE恢复 | 收藏／查看历史按ID重开API原型；网页由后续lookup报告补齐。 |
| [saved-reconcile-2026-10-11](saved-reconcile-2026-10-11.md) | M2-03／M3-01 | 延迟／故障模拟＋KDE | 关闭等待本地写入、失败暂停与返回列表重读；完整详情仍缺。 |
| [saved-tag-search-2026-10-11](saved-tag-search-2026-10-11.md) | M2-02／M3-01 | KDE＋故障模拟 | 收藏／历史查看页标签跨入口搜索与等待写入；不是独立标签浏览页。 |
| [lookup-webpage-2026-10-12](lookup-webpage-2026-10-12.md) | M2-03／10／M3-01 | 真实双路径／CDN＋KDE | 按ID网页重开与当前分级核验；真实API失败回退只模拟。 |
| [variants-2026-10-12](variants-2026-10-12.md) | M1-01／M2-03 | API／网页实测＋解析／前端＋构建 | 声明变体尺寸／大小／格式接入；该轮WebView hidden，无可见发布，也无高清正文。 |
| [links-2026-10-12](links-2026-10-12.md) | M2-03 | 真实元数据＋离线校验／构建 | 帖子／source按钮与Rust校验；系统浏览器实际打开未验。 |
| [tag-types-2026-10-12](tag-types-2026-10-12.md) | M2-03 | 真实网页＋夹具／前端＋构建 | 网页类型映射、画师与投稿者分开；此轮API未知类型后来由v2报告补充。 |
| [api-v2-2026-10-12](api-v2-2026-10-12.md) | M2-03／10 | 6次匿名API＋夹具／构建 | 列表／按IDv2＋include_tags类型映射；可见交互与其他平台未验。 |
| [desktop-metadata-2026-10-12](desktop-metadata-2026-10-12.md) | M2-02／03／10 | 真实Rust→IPC＋hidden WebView | 三种偏好下元数据、9次补全／6次CDNdecode通过；不是可见查看页或真实故障回退。 |

## 下载与交付、文档

| 报告（日期在文件名） | 任务ID | 证据类型 | 结论与限制 |
| --- | --- | --- | --- |
| [download-writer-2026-10-12](download-writer-2026-10-12.md) | M3-02／03 | 12项写盘测试／216项完整Rust＋构建 | 有界流式写盘与不覆盖提交／取消／未知回执；Sample正文超时，无下载网络／IPC／UI。 |
| [trial-2026-10-12](trial-2026-10-12.md) | M2-09／M5-05／06 | 类型＋20项相关前端＋正常Release | 名称／网站favicon／壁纸入口调整和原生试用快照；非AppImage，可见桌面待验。 |
| [documentation-2026-10-12](documentation-2026-10-12.md) | M0-01／M5-05 | 文档静态一致性 | 本次整理的任务ID、链接／锚点、证据覆盖与历史摘要检查；结果见报告，不新增功能验收。 |

## 结构化证据与夹具

原始JSON全部保留如下。包含请求／结果与环境摘要，不包含账号凭据；瞬时网络结果需在新轮次单独记录，不覆盖旧文件。

| JSON | 关联说明 | 内容／边界 |
| --- | --- | --- |
| [source-probe-2026-10-10.json](source-probe-2026-10-10.json) | [报告](m0-prototype-2026-10-10.md) | 初始Rust匿名探测：yande列表／CDN与Konachan受限 |
| [dual-path-source-2026-10-10.json](dual-path-source-2026-10-10.json) | [报告](dual-path-2026-10-10.md) | 逐站API／网页匿名读取 |
| [linux-kde-2026-10-10.json](linux-kde-2026-10-10.json) | [报告](m0-prototype-2026-10-10.md) | 历史宿主／桌面／显示／工具采集 |
| [performance-2026-10-11-run1.json](performance-2026-10-11-run1.json) | [报告](performance-2026-10-11.md) | 离线SVG场景／帧采样／进程树 |
| [tag-search-source-2026-10-11.json](tag-search-source-2026-10-11.json) | [报告](tag-search-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [order-source-2026-10-11.json](order-source-2026-10-11.json) | [报告](order-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [score-source-2026-10-11.json](score-source-2026-10-11.json) | [报告](score-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [area-source-2026-10-11.json](area-source-2026-10-11.json) | [报告](area-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [ratio-source-2026-10-11.json](ratio-source-2026-10-11.json) | [报告](ratio-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [score-range-source-2026-10-11.json](score-range-source-2026-10-11.json) | [报告](score-range-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [dimensions-source-2026-10-11.json](dimensions-source-2026-10-11.json) | [报告](dimensions-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [aspect-range-source-2026-10-11.json](aspect-range-source-2026-10-11.json) | [报告](aspect-range-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [tag-completion-source-2026-10-11.json](tag-completion-source-2026-10-11.json) | [报告](tag-completion-2026-10-11.md) | 匿名查询契约／样本摘要；具体反例与限制见关联报告 |
| [lookup-webpage-source-2026-10-12.json](lookup-webpage-source-2026-10-12.json) | [报告](lookup-webpage-2026-10-12.md) | 匿名部署实测／脱敏样本依据 |
| [variants-source-2026-10-12.json](variants-source-2026-10-12.json) | [报告](variants-2026-10-12.md) | 匿名部署实测／脱敏样本依据 |
| [links-source-2026-10-12.json](links-source-2026-10-12.json) | [报告](links-2026-10-12.md) | 匿名部署实测／脱敏样本依据 |
| [tag-types-source-2026-10-12.json](tag-types-source-2026-10-12.json) | [报告](tag-types-2026-10-12.md) | 匿名部署实测／脱敏样本依据 |
| [api-v2-source-2026-10-12.json](api-v2-source-2026-10-12.json) | [报告](api-v2-2026-10-12.md) | 匿名部署实测／脱敏样本依据 |
| [tag-webpage-source-2026-10-12.json](tag-webpage-source-2026-10-12.json) | [报告](tag-webpage-2026-10-12.md) | 匿名部署实测／脱敏样本依据 |
| [preview-cache-live-2026-10-12.json](preview-cache-live-2026-10-12.json) | [报告](preview-cache-live-2026-10-12.md) | 两进程真实JPEG路径／计数／摘要 |
| [sample-body-source-2026-10-12.json](sample-body-source-2026-10-12.json) | [报告](download-writer-2026-10-12.md) | Sample正文读取失败证据；不是完整图片或下载成功 |

解析夹具和离线回放说明见[fixtures README](../../src-tauri/fixtures/README.md)。夹具只证明该样本契约，正常页／空页／挑战页／错误页不能混淆，不执行远端脚本。

## 新增与维护规则

每轮报告写任务ID、日期、实际环境／构建类型、可重复命令、实际结果、失败与未验边界；保存脱敏JSON／夹具并在此索引。真实写回另记录授权范围、原状态、恢复结果；秘密不进入报告。相同日期另一个批次用不同文件名，不覆盖历史数据。修正历史报告事实错误时标注修正日期和依据，当前进度只更新TODO，不回写“后来已完成”来改变当时结论。

可复用以下报告结构；字段只填写实际取得的证据，缺项明确“未采集／未验证”：

~~~text
# 任务行为与日期
关联任务：M…；代码来源：提交SHA＋本轮未提交改动／构建特性
范围与环境：站点／账号作用域（脱敏）、平台／桌面／显示、数据目录
产物与方法：源码／夹具／JSON、命令与参数、批次目录
实际结果：成功／失败、数量与关键反例；模拟／真实／hidden／可见分别记录
失败／恢复：原状态、故障、清理或恢复结果，仍有残留及原因
限制与接续：没有验证的场景、对应TODO缺口；不从有限证据推断整体完成
~~~

本次整理前的入口全文有[8份原文快照](../history/README.md)；这里的日期报告和JSON未搬迁或删减。
