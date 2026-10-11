# 源站适配与账号同步审视记录

核对日期：2026-10-10。第 1–7 节保留原研究证据，首轮 Rust／桌面原型见第 8 节；后续 API／网页双路径实测见第 9 节。账号与完整双站能力尚未通过。

## 1. 本轮范围

- Tauri 2 + Rust；Linux KDE／GNOME + Wayland + x86_64／Flatpak，macOS 26+／Apple Silicon。
- 应用配置、历史、下载记录、本地收藏只在本机保存。
- 登录 Konachan／yande.re 后读取已有收藏／个人评分，应用内明确操作写回对应源站账号；不需要自建服务。
- 匿名使用本地收藏；登录后主收藏操作针对源站，同时保留独立本地收藏入口。历史本地收藏不自动上传。
- 网页抓取属于 API 受限时的候选读取回退；实际访问、字段与写入能力分别验收。
- 不新增移动端、评论、上传、编辑标签或站点管理功能。

## 2. Konachan 本轮匿名实测

使用少量普通 HTTPS GET，未提交凭据、未登录、未执行写操作、未下载图片本体。

| 请求 | 本环境结果 |
| --- | --- |
| https://konachan.com/post.json?limit=1&tags=rating%3Asafe | HTTP 403，text/html，含挑战页特征 |
| https://konachan.com/post?tags=rating%3Asafe | HTTP 403，text/html，含挑战页特征 |
| https://konachan.com/robots.txt | HTTP 403，text/html |

结论：本环境并不是“只有 JSON 被拒、正常网页可读”。更换为 HTML 解析尚不能解决访问问题。网页工具可显示历史页面，不能作为 Rust 客户端连通成功的证据。当前无法读取 robots.txt，也不据此推断站点允许或禁止全部抓取。

实施前在用户实际网络重测正常 HTML、登录路径和图片 CDN，核对可读取的站点访问规则。遇到挑战页应识别并停止无效解析／重试；不将代理轮换、浏览器指纹伪装或自动验证码处理纳入常规方案。

## 3. Moebooru 参考版本与发现

仓库：[moebooru/moebooru](https://github.com/moebooru/moebooru)。

本轮通过 GitHub tree API 得到快照，并按固定提交读取模型、前端、模板与许可证源码：
`9b008e51df05449e5fbacc003b5a48c353f2d02e`。

此提交只代表上游快照，不能代表 Konachan 或 yande.re 的实际部署版本。

控制器与路由本轮通过网页读取 master 分支内容；补充固定提交复核的联网操作未获批准，不能宣称这些文件也已完成固定版本核验。下表区分相应引用来源。

| 参考文件 | 已核对发现 | 对客户端的影响 |
| --- | --- | --- |
| [post_controller.rb](https://github.com/moebooru/moebooru/blob/master/app/controllers/post_controller.rb) | vote 动作：不带 score 分支读取当前用户该图评分；写分支校验 score 后返回更新数据 | 可作为读取／设置接口线索；路由方法、权限、部署响应与 CSRF 必须核对 |
| [vote.js](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/javascript/src/classes/vote.js) | 前端定义 REMOVE=0、GOOD=1、GREAT=2、FAVORITE=3，并通过 post/vote.json 设置 | 收藏属于个人评分状态；不能只看旧帮助文档的 +1／-1 |
| [vote_methods.rb](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/vote_methods.rb) | 正值创建／更新用户投票；0 删除投票；实际范围受配置约束 | 表达为设置目标状态，取消收藏的评分影响需明确；重复提交语义待部署验证 |
| [api_methods.rb](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/api_methods.rb) | 图片 score 是总分；batch_api_data 的 votes 另外保存当前用户各图个人评分 | aggregate_score 与 my_vote 分开；公共元数据缓存与账号状态镜像分开 |
| [sql_methods.rb](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/models/post/sql_methods.rb) | 查询构建有收藏与个人投票条件，分别关联用户与投票记录 | 收藏／评分历史的分页读取存在上游线索；具体标签语法与完整性仍需核验 |
| [user_controller.rb](https://github.com/moebooru/moebooru/blob/master/app/controllers/user_controller.rb) | check 区分未知用户、密码错误、成功，并在成功路径保存 Cookie／返回派生凭据 | 不能把公开用户搜索或 HTTP 200 当作身份验证；响应可能含秘密，必须脱敏 |
| [application_controller.rb](https://github.com/moebooru/moebooru/blob/master/app/controllers/application_controller.rb) | 包含 API key、session、login/password_hash 等认证路径，并启用 Rails 防伪保护 | 不假定站点支持全部路径；网页写入需保持会话和核对 CSRF |
| [routes.rb](https://github.com/moebooru/moebooru/blob/master/config/routes.rb) | vote 写路由接受 POST／PUT；user/check 为 POST | 控制器存在读取分支不意味着 GET 一定可调用；测试按真实路由，不猜方法 |
| [post/show.html.erb](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/views/post/show.html.erb) | 可显示详情中内嵌 Post.register_resp(JSON) | HTML 回退可提取结构化数据；禁止执行页面脚本，实际站点结构需样本确认 |
| [post/index.html.erb](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/app/views/post/index.html.erb) | 列表通过其他渲染部分组织数据，另有预加载图片 JSON | 不能把详情的结构化数据位置套到所有列表；预加载 JSON 不一定是完整图片元数据 |
| [LICENSE](https://github.com/moebooru/moebooru/blob/9b008e51df05449e5fbacc003b5a48c353f2d02e/LICENSE) | ISC 许可要求复制时保留版权和许可声明 | 借鉴契约无需运行上游；直接复用代码／素材先核对具体来源与许可 |

上游帮助模板仍有匿名投票等旧描述，与当前控制器不同；上游的文档、前端、模型也要交叉核对。

建议借鉴：图片变体模型、标签类型、公共数据／个人投票分离、评分与收藏关系、错误回执与分页查询。保留当前客户端栈；不运行上游 Rails、PostgreSQL、ImageMagick 或遗留 jQuery 界面。

## 4. Provider 能力与契约验收

每站点维护独立能力：列表、详情、标签、认证、收藏读取、个人评分读取、设置／清除个人评分，以及对应 API／HTML 路径。认证通过不代表全部读写可用。

按 TODO 的 M0／M2／M4 分阶段取得以下契约；M0 先验证核心链路与认证线索，正常 HTML 仅在需要读取回退时验证，完整账号读写在 M4 验收。不能把全部增强接口／HTML 解析变成建工程前置条件：

- JSON 列表与详情形状、图片 URL／变体、分级、分页结束／空结果／缺失字段语义。
- 正常 HTML 的结构化数据／DOM 位置、字段完整性、下一页链接；挑战／登录／错误页的拒绝样本。
- 当前账号可靠标识；错误密码／失效凭据的业务响应，不仅检查 HTTP 状态。
- 收藏与评分全量枚举方式、各评分档位、当前单图个人状态、移除／重新评分的含义。
- 写入方法、参数、认证／CSRF、业务失败、成功返回与读回确认；确认真实部署是否沿用 0–3 模型。
- 总分变化与个人评分变化的区别；缺图／删除图／权限隐藏与取消收藏的区别。
- 限速、重试与响应版本信息；没有增量游标／ETag 时不用虚构的乐观并发接口。

契约样本脱敏保存，不提交 Cookie、密码哈希、API key 或包含它们的 URL。正常 HTML 样本目前尚未通过本环境获取，解析能力不能提前标记完成。

## 5. 同步一致性与恢复

源站账号记录作为远端权威，本地镜像供展示与离线读取。偏好／历史／下载文件不上传源站。

- 操作绑定站点、稳定账号 ID、图片 ID、目标状态、本地序列与基准远端状态；同图串行，合并尚未提交的连续目标。
- 流程：保存待提交操作 → 写源站 → 读取权威状态／核对返回 → 提交本地镜像与完成状态。
- 超时：结果未知 → 先读远端 → 已达目标则完成，否则检查冲突再重试；不盲目重复累加评分。
- 网页端修改：前台／集合页刷新读取最新状态；旧队列重放前核对基准。没有源站条件写入则保留竞态说明。
- 全量对账：扫描完整、未被分级截断且成功是最低条件；源站普通分页若不保证一致快照，缺项先标待核验，检查单项状态后才清理。失败、半页、分级隐藏、删图／权限变化不会清空收藏。
- 换账号：取消旧账号请求、暂停其操作、隔离私有状态；不向新账号重放。退出不删本地下载与收藏。
- 本地收藏与源站收藏有清晰标识；没有登录或源站只读时不能显示“已同步”。
- 初始化同步不得覆盖网站；禁止自动将历史本地收藏批量推送源站。

## 6. 测试与工程边界

- 单元／契约测试：解析字段、挑战页／布局变更、评分映射、分页完整性、账号隔离、队列合并、乱序／未知结果／冲突、重启恢复。
- 模拟服务验证写回与故障；真实站点验证使用专门测试记录，操作后恢复原状态。当前研究未使用任何真实账号凭据或写入。
- Linux Flatpak／Mac 分别验证安全存储、会话、资源协议、壁纸与 Release 浏览性能。
- HTML 解析和账户同步不得拖慢滚动：有界 CPU／网络队列、低优先级集合刷新；主界面只收到有限结构化数据。
- 应用规范以 [TODO](TODO.md) 的工程与交付要求为准；权限参考 [Tauri Security](https://v2.tauri.app/security/)，可选 Mac 更新参考 [Updater](https://v2.tauri.app/plugin/updater/)。

当前完成的是源码审视、读取探测和规划；不是网页抓取／认证／同步实现。

## 7. 历史 API 核对结果（2026-10-08／10-10）

### 历史文档与实测证据

核对日期为 2026-10-08；实测为少量匿名只读请求，仅检查元数据，没有执行登录、投票或其他远端写入，也没有下载图片文件。

| 能力 | Konachan | yande.re | 开发结论 |
| --- | --- | --- | --- |
| 图片列表 `/post.json`，`tags/limit/page` | 官方文档确认；本环境一次实测返回 HTTP 403 | 实测 HTTP 200，默认返回数组 | 共用业务模型，各自独立适配；Konachan 运行接入待核验 |
| v2：`api_version=2&include_tags=1` | 未实测成功，不预设支持情况 | 官方 wiki 确认；实测对象包含 `posts` 和 `tags` | 按站点选择版本，避免把对象当数组解析 |
| 标签 `/tag.json` | 文档区分 `name` 精确匹配与 `name_pattern` 搜索 | `name_pattern=landscape*&order=count&limit=2` 实测返回两条 | 自动补全不能直接照搬旧报告的 `name` 模板 |
| 评分、尺寸、比例、时间等查询 | 官方搜索速查表有说明 | API 文档说明支持网站的标签与元标签；具体组合仍需测试 | 用结构化筛选器生成查询，另保留原始标签输入 |
| 最近热门 `/post/popular_recent.json?period=1d` | 旧报告／上游源码线索，站点实测待做 | 实测返回 40 条，含 `s/q/e` 三种分级 | 热门结果不能假定已经按用户分级筛选 |
| 日／周／月热门、随机查询 | 待核验 | 待核验；上游存在热门动作，不能替代部署站点验证 | 支持矩阵确认后再开放入口 |
| 图片实际加载／下载 | 未验证 | 列表包含预览、sample、JPEG、原文件 URL；文件请求未验证 | API 成功与 CDN 下载成功必须分别验收 |
| 源站登录 | 官方文档描述 login／password_hash；认证未实测 | 2026-10-10 重读官方文档，描述 login／password_hash；认证未实测 | 首版分别适配，建立可靠的只读身份验证；公共请求成功不代表登录成功 |
| 源站收藏／个人评分 | 部署契约与认证操作未实测 | 部署契约与认证操作未实测 | 纳入首版读写同步；参考 Moebooru 后逐站验证，评论不纳入 |
| 网页抓取回退 | 2026-10-10 本环境 API、列表 HTML、robots.txt 均返回 403，列表／API 为挑战页 | 暂无必要切换 | 网页可访问且契约通过后才启用；不能把抓取当作已经解决 403 |
| 请求路径 | 客户端连通性待验证 | 本次浏览器 CORS 条件未完整验证 | 应用统一由 Rust 发起 HTTP；不依赖浏览器 CORS，但仍需处理源站拒绝／限流 |

来源：[Konachan API](https://konachan.com/help/api)、[Konachan 搜索速查表](https://konachan.com/help/cheatsheet)、[yande.re API](https://yande.re/help/api)、[yande.re v2 wiki](https://yande.re/wiki/show?title=api_v2)。yande.re 页面在网页读取工具中失败，但通过已批准的直接 HTTPS 请求读取成功。

重要实现约束：

- 两站 API 文档均写单次图片列表上限 100；首版建议每页 24–48 条，不依赖更大上限。上游代码可能与站点文档不同，以目标站点契约验证为准。
- 2026-10-10 使用相同匿名读取路径重新请求 Konachan 列表 API、列表网页与 robots.txt，均 HTTP 403；API／网页包含挑战页特征，没有有效图片列表。网页读取工具能显示历史页面，不等同于本机 Rust HTTP 可读取。仍需目标客户端网络验证，不能只改解析方式就承诺成功。
- 候选查询：`rating:safe order:score`、`width:1920.. height:1080.. ratio:16:9`。Konachan 文档可支持这些语法；两站及组合结果仍需分别验收。
- 热门接口对 `tags` 等过滤参数是否生效要实测；若需客户端过滤，可能少于 40 条，不能把被过滤掉的条目当作可继续分页的证据。
- 随机查询若没有稳定分页，不套用普通无限滚动；设计为换一批，并去重。
- 内容分级是本地应用业务规则：支持 All／Safe／Questionable／Explicit，首次默认 All 并持久化选择。查询、热门、混合结果、收藏展示和缓存展示统一应用。用户选择 Safe 时，原始查询不能意外覆盖该限制；All 允许全部分级，但不绕过源站账号或服务权限。
- `author` 是列表中的投稿者字段，不能直接标成画师；画师身份应依据 artist 类型标签或明确的站点数据。
- 两站登录文档的密码哈希盐不同；不能设计成只换域名的同一认证实现。密码哈希也按凭据保护，日志不得记录。
- 官方文档的投票说明与当前 [Moebooru 上游控制器](https://github.com/moebooru/moebooru/blob/master/app/controllers/post_controller.rb) 存在差异。上游只能用于排查，不能代表两站当前部署行为。

## 8. M0-03／M0-04 实施证据（2026-10-10）

本机 Rust reqwest 0.12.28、rustls，匿名 GET，无 Cookie／认证／自动重定向。先以 curl 获取 3 条 Safe 列表与官方 API 文档，再使用实际 Rust provider 验证；未运行账号登录或写入。记录：[Rust 探测 JSON](docs/validation/source-probe-2026-10-10.json)、[脱敏夹具](src-tauri/fixtures/yandere-safe.json)、[WebView 验证](docs/validation/m0-prototype-2026-10-10.md)。

| 能力 | yande.re 本次结果 | Konachan 本次结果 |
| --- | --- | --- |
| 匿名列表 `/post.json` | Safe、page=1、limit=3：200，JSON 数组且解析 3 条；桌面 Safe、limit=24：24 条进入 UI | Safe、page=1、limit=3：403、text/html，返回 access_restricted；不作为空列表 |
| 预览 CDN | `assets.yande.re/data/preview/…jpg` 首图 GET 17,816 字节，image/jpeg＋JPEG 签名通过；桌面首批预览解码通过 | 未获列表，未验证，CDN 域名白名单尚未开放 |
| 详情／标签 | 本轮未测；第 7 节历史结果不能替代当前部署验证 | 未测 |
| HTML 回退 | 未实现，无需替代已通列表 API | 本轮仅重测 Rust API；历史 HTML 403 仍是独立阻碍，未实现回退 |
| 认证／稳定账号身份 | 未测、未实现 | 未测、未实现 |
| 收藏／个人评分读取 | 未测、未实现 | 未测、未实现 |
| 写入／撤销／恢复 | 未测、未实现 | 未测、未实现 |

原型只接收结构化分页／分级输入，不接受 UI 提供任意 URL。预览 URL 必须为已验证的 HTTPS 域名和 JPEG 预览路径；拒绝用户名、密码、非标准端口、query、fragment 和重定向。Rust 侧限额读取与验证响应，UI 仅收到代次资源标识；同代次预览去重，换查询旧请求取消、旧标识失效。离线 SVG 为项目自绘占位图，不保存源站图片素材。

当前只实现列表与低分辨率预览，未实现 sample／原图／下载；不能将预览成功当作所有图片变体通过。All／Questionable／Explicit 的本次真实请求尚未验证，分级未知值和过滤仅有离线测试证据。评分是 aggregate_score，未推断个人评分或画师身份。

## 9. API／网页双路径实施与实测（2026-10-10）

方法：少量匿名 curl 读取正常列表网页，随后使用实际 Rust `connection_probe` 分别请求两站 API 和网页，统一 Safe／page=1／limit=3；无认证、无远端写入、禁用重定向。只保存白名单元数据、裁剪结构夹具及脱敏结果，原始临时页面／响应头清理。证据：[Rust 双路径结果](docs/validation/dual-path-source-2026-10-10.json)、[网页夹具](src-tauri/fixtures/yandere-list.html)、[验证记录](docs/validation/dual-path-2026-10-10.md)。

| 能力／路径 | yande.re 本轮结果 | Konachan 本轮结果 |
| --- | --- | --- |
| 列表 API | HTTP 200，解析 3 条；KDE WebView 24 条＋首批预览解码通过 | HTTP 403，access_restricted |
| 列表网页 `/post` | HTTP 200，解析 3 条及下一页链接；KDE WebView 24 条＋首批预览解码通过 | HTTP 403，挑战页特征；网页适配保持未启用 |
| 网页数据结构 | `#post-list #post-list-posts` 图片 ID，与独立 `Post.register(JSON)` 注册语句匹配；不执行网页 JS | 未取得正常结构，不套用 yande.re 契约 |
| 网页分页 | 下一页 `.pagination a.next_page[rel=next]` 的源站／路径／page／limit／tags 校验通过；缺分页容器时结束状态未知 | 未验证 |
| 自动 API→网页回退 | 逻辑通过模拟测试；实际 API 当前可用，未用真实 API 受限场景证明恢复 | 两路均受限，不能声称回退解决访问 |
| 详情／标签／账号／写入 | 本轮未实现或新增部署验证 | 本轮未验证 |

两条 yande.re 路径在相同 Safe／limit=3／page=1 请求下返回集合不同：API 为 1270237／1270235／1270233，网页为 1270237／1270233／1268663。差异原因尚未核定，不能假定逐页等价。原型固定同查询后续分页路径；切换连接方式重开第一页；路由自动回退若发生于后续页要求重启查询，不混合分页结果。完整搜索／排序等价性留待 M2-10。

默认 API 优先；仅 yande.re 已验证的网页列表允许一次回退，保留回退原因。有效空结果、网络错误、限流、登录要求、资源范围错误不触发回退。网页失败保留 API 错误代码和网页错误；挑战／登录／布局变化／元数据缺失不作为空列表。所有 HTML 解析复用有界阻塞任务，图片仍走原受控预览协议。

## 10. M0-06 账号模拟边界（2026-10-10）

新增 Rust 身份确认／会话代次及账号绑定个人评分核心，进程内服务替身的 9 项测试通过；加上原有测试共 27 项通过。证据与真实测试／恢复方案见 [账号模拟记录](docs/validation/auth-simulation-2026-10-10.md)。本轮无网络认证探测、真实凭据或远端写入，源站能力矩阵不升级。

模拟区分认证身份与公开成功，拒绝错误账号／站点、过期会话、跨图片个人评分；缺失评分保留未知。候选 0–3／3 分收藏仅用于模拟测试，实际站点评分范围及收藏耦合仍待部署验证。API／网页认证适配、登录界面、安全存储、持久镜像与写回队列尚未实现；不能据此声明已支持源站登录或同步。

## 11. yande.re 基础标签搜索（2026-10-11）

匿名curl读取官方API文档／搜索速查表均200，核对列表page／limit／tags、包含组合和负号排除；网页工具404不作为本机契约证据。随后Rust客户端顺序GET、禁用重定向、Safe／limit=3，无凭据／账号写入／图片正文，最终结果见[脱敏探测JSON](docs/validation/tag-search-source-2026-10-11.json)和[完整验证记录](docs/validation/tag-search-2026-10-11.md)。

yande.re API／网页分别通过landscape、landscape＋genshin_impact、landscape排除genshin_impact、排除查询第二页及专用不存在标签；前四类各3条，标签／Safe核对通过，两路径各自第一页与第二页样本无交集。网页下一页链接保持完整标签／分级／页数；两路径排序／集合仍不同，不宣称逐页等价。

正常空网页缺图片列表容器，含`#post-list > .content`、明确空结果文案及空`#paginator`；也包含公共登录弹窗。已修复误报login_required，只接受明确空结构，其他布局变化、挑战和真实登录表单仍拒绝。保存裁剪[空网页夹具](src-tauri/fixtures/yandere-search-empty.html)，原始临时官方页面／空页已清理，不执行脚本或保留表单令牌。

能力仅提升yande.re最多两项包含／排除标签的API／网页读取；新增搜索框与查看页标签检索。离线仅三条夹具精确匹配，不模拟别名。真实WebView的两条搜索／预览链路通过；Konachan本轮未重测，标签补全／详情／高级筛选／账号和真实写回状态不变。API受限→网页的真实自动回退仍未由本轮制造／验收。
