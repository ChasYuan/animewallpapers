# 源站能力与契约审视

整理基准：2026-10-12。此文件是**当前实现采用的能力／语义与证据边界**，不是接口可用性的实时保证。本次未重新探测源站，所有日期指已有记录；任务清单见[TODO](TODO.md)，逐轮报告／JSON见[验证索引](docs/validation/README.md)，原研究全文见[历史快照](docs/history/README.md)。

## 当前能力矩阵

| 能力／路径 | yande.re 当前实现与最近证据 | Konachan |
| --- | --- | --- |
| 匿名列表／基础搜索 API | 2026-10-12采用post.json v2＋include_tags，读取posts与tags；Safe前两页等专项通过 | 最近应用实测2026-10-10为403，未启用正常读取 |
| 列表／搜索网页 | DOM图片ID与独立注册JSON、分页链接校验；已有真实读取／KDE证据，不执行抓取脚本 | 正常HTML未取得，不套用yande.re结构 |
| 按ID重开 API／网页 | 精确身份／当前分级校验，正常缺图与隐藏返回空结果；收藏／历史已有应用入口 | 未验证，保留本地记录，不虚构站点样本 |
| 标签前缀 API／网页 | 两路径已独立验证，自动有限回退已接入；2026-10-12元数据IPC复验通过 | 未验证／未开放 |
| 标签类型 API／网页 | 同次响应映射一般／画师／作品／角色，未知类型保留 | 未验证 |
| 投稿者／原始来源／变体声明 | 已接入公开元数据及链接校验；来源不等于画师，字段声明不证明正文 | 未验证 |
| 预览CDN | assets.yande.re受控JPEG路径，真实读取／解码及两进程冷热缓存有证据 | 资源白名单未开放，未验证 |
| Sample／JPEG高清／原文件正文 | 元数据有证据；2026-10-12 Sample连接／TLS超时，正文／解码未验；无生产入口 | 未验证 |
| 自动API→网页故障恢复 | 列表／单图／补全逻辑有模拟；真实复验自动走API，不能说真实故障恢复已过 | 两路历史均受限，未解决 |
| 总分／尺寸／站点比例与部分排序 | 2026-10-11分别有目标部署专项；多数仅Safe、无用户标签短分页 | 未验证 |
| 热门24h／日／周／月 | 历史40条接口响应仅线索，生产入口未开放；当前下一优先契约 | 未验证 |
| 随机／独立标签页 | 有上游／旧资料线索，无完整部署／应用验收 | 未验证 |
| 登录／稳定账号／安全存储 | 9项身份／个人评分模拟；无真实认证或持久会话生产适配 | 同左，通行候选不等于认证 |
| 既有收藏／个人评分读取 | 未实现生产集合读取／镜像，初始表与模拟不升级能力 | 未验证 |
| 写回／撤销／冲突恢复 | 未实现／未获真实操作验收；收藏评分耦合待部署确认 | 未验证 |

证据入口：[双路径](docs/validation/dual-path-2026-10-10.md)、[API v2](docs/validation/api-v2-2026-10-12.md)、[按ID网页](docs/validation/lookup-webpage-2026-10-12.md)、[标签网页](docs/validation/tag-webpage-2026-10-12.md)、[有限回退](docs/validation/tag-fallback-2026-10-12.md)、[真实IPC](docs/validation/desktop-metadata-2026-10-12.md)、[真实缓存](docs/validation/preview-cache-live-2026-10-12.md)、[Sample阻碍／写盘](docs/validation/download-writer-2026-10-12.md)。

## 已验证的查询语义

以下仅适用于记录所述yande.re部署、范围和日期。真实API／网页集合与顺序存在差异；不能推断逐页等价、完整稳定快照或全部分级组合可用。

| 项 | 当前语义与保护 | 证据 |
| --- | --- | --- |
| 搜索／分级／分页 | 最多2项字面包含／负号排除；分级独立生成，不接受标签框元语法注入；同查询固定读取路径，切换重开第一页 | [搜索](docs/validation/tag-search-2026-10-11.md) |
| 发布顺序 | 旧到新用order:id，候选id_asc被部署忽略；默认新到旧沿用站点，网页页内ID不保证降序；ID不等于精确发布时间 | [发布顺序](docs/validation/order-2026-10-11.md) |
| 总分排序 | order:score／score_asc，允许同分，逆序报错；同分跨页重复／漏项不由客户端去重消除 | [总分](docs/validation/score-2026-10-11.md) |
| 面积排序 | mpixels／mpixels_asc；正宽高、排除flash标签，u64宽×高校验，不重新排序掩盖契约错误 | [面积](docs/validation/area-2026-10-11.md) |
| 宽高比排序 | landscape降序按精确交叉乘积校验；portrait升序补读有逆序反例，两路径升序请求前拒绝 | [比例反例](docs/validation/ratio-2026-10-11.md) |
| 总分范围 | 单边／闭区间／相等，±1000000000整数；真实超界报契约错误；负范围有空结果证据，不宣称发现负分图 | [范围](docs/validation/score-range-2026-10-11.md) |
| 宽高范围 | 单边／闭区间／相等，1–100000整数；另一轴保正尺寸、排除flash，几何条件合成避免覆盖；越界报错 | [宽高](docs/validation/dimensions-2026-10-11.md) |
| 站点比例范围 | 0.01–100、最多3位小数；以宽÷高四舍五入到千分单位匹配，不是精确比例区间；输入超精度拒绝 | [比例范围](docs/validation/aspect-range-2026-10-11.md) |
| 标签前缀 | name=字面前缀*；name_pattern部署被忽略，name字面值为包含匹配，不可称精确；300ms防抖、8项、至少2字符 | [API补全](docs/validation/tag-completion-2026-10-11.md)、[网页补全](docs/validation/tag-webpage-2026-10-12.md) |
| 标签类型 | 一般0／artist1／copyright3／character4；API v2字符串映射／网页register_tags校验，circle等未知保留；count为全站总数 | [网页类型](docs/validation/tag-types-2026-10-12.md)、[API类型](docs/validation/api-v2-2026-10-12.md) |
| 文件变体／来源 | Preview正文尺寸与列表显示尺寸分开；Sample／JPEG／原文件只声明尺寸格式字节，未知不补猜；source不是画师身份 | [变体](docs/validation/variants-2026-10-12.md)、[链接](docs/validation/links-2026-10-12.md) |

默认API优先；仅对已验证能力允许一次网页回退。列表路由允许access_restricted／endpoint_unavailable／unexpected_response／contract，补全另允许tag_contract；有效空结果、network／超时、限流、取消／繁忙等不借换路径重试。补全两路共用8秒总预算。错误码以源码为准，身份／登录失败不当匿名空结果。详见providers.rs、providers/tags.rs及对应记录。

HTML仅解析校验过的DOM／独立JSON；挑战／登录／布局变化／解析失败是错误。预览固定HTTPS域名／路径、禁重定向和任意URL／本地文件；凭据不送CDN。unknown分级不误归Safe，热门或混合结果也需执行全局分级。

## 下一项：热门契约

关联M0-03／M2-06。2026-10-08历史popular_recent.json?period=1d记录为40条含s／q／e；这是历史匿名元数据证据，不代表当前接口、滚动24h语义、过滤参数有效或可分页。

下一轮先分别验证24h与日／周／月：方法／参数、站点时区和日期、周期起止、排序、上限／下一页／结束、tags／rating实际生效、缺字段与错误形状。若需客户端分级过滤，少于上限不能推断源站结束；若无稳定分页就明确有限列表。保存脱敏JSON后接入共用SearchSpec／能力模型，不让旧标签查询覆盖全局分级。随机与Vote排序单独核验。

## Konachan验证与账号边界

用户2026-10-12报告正常浏览器手动Cloudflare验证后可用；本应用未复验。通行Cookie有期限，不代表已登录，也不保证Rust复用；按[会话候选方案](docs/KONACHAN_SESSION_PLAN.md)实验，不读日常浏览器凭据、不伪装指纹／代理轮换／自动解题，不引入常驻自动化浏览器。

账号必须确认稳定远端ID。部署评分范围、最高分与收藏耦合、集合完整性、网页CSRF／方法／回执逐站验证；旧帮助的+1／-1与上游0–3不能混用。操作持久化后同图串行／合并，超时先读回核验；账号切换暂停旧队列，远端缺项待核验，不删本地收藏／文件。真实写回须专门授权、记录并恢复原状态，当前仅[模拟](docs/validation/auth-simulation-2026-10-10.md)。

## 官方与上游来源的证据层级

- 目标官方线索：[yande.re API](https://yande.re/help/api)、[v2 wiki](https://yande.re/wiki/show?title=api_v2)、[搜索帮助](https://yande.re/help/cheatsheet)、[Konachan API](https://konachan.com/help/api)、[搜索帮助](https://konachan.com/help/cheatsheet)。既有网页工具失败与本机HTTPS成功分别记录，官方描述不替代部署样本。
- Moebooru固定研究提交为9b008e51df05449e5fbacc003b5a48c353f2d02e，模型／前端／模板／ISC已核对；早期控制器／路由读取master，未宣称同次固定版本核验。后续固定／master旁证各见 dated 报告与[整理前全文](docs/history/2026-10-12/SOURCE_ADAPTER_REVIEW.md.txt)。
- 上游是字段／路由线索，不代表两站部署版本。直接复制代码／素材须保留具体来源许可；当前favicon与固定版本字节一致，见[图标说明](src-tauri/icons/README.md)。
- 本次整理无新增网络探测、认证、账号秘密、写入或可见交互证据；旧报告的缺项不自动成为当前实现状态。
