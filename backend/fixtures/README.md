# M0 脱敏读取样本

`viewer-animation.png`：2026-10-16用Python标准库struct／zlib自生成的2×2单帧APNG（132B、半透明红色），仅用于验证高清查看拒绝动画容器；无源站素材或第三方许可。静态RGBA8／RGBA16夹具由Rust测试现场生成。

`yandere-popular-recent.json`／`yandere-popular-day.json`／`yandere-popular-week.json`／`yandere-popular-month.json`：2026-10-12匿名GET四种热门接口；日历日期2026-10-10。保留公开基础字段、受控preview URL和created_at，不含账号、高清URL或图片正文。真实批次为40／38／40／40张，所测标签／分级／分页参数被忽略，分级由Rust在有限批内执行；时区／错误／字段与证据边界见[热门报告](../../docs/validation/popular-contract-2026-10-12.md)。不将这些夹具当作生产离线热门。

`yandere-safe.json`：2026-10-10 通过本机匿名 HTTPS GET
`https://yande.re/post.json?limit=3&tags=rating%3Asafe` 获取；仅保留图片标识、尺寸、投稿者、总分、分级、标签和预览 URL。
不包含 Cookie、账号状态或认证数据。当前三条均为 Safe，不能证明 All／Questionable／Explicit 查询已实测。

离线预览由本项目代码绘制 SVG，不保存或分发源站图片素材。离线重放仍经过同一 Rust 解析与资源协议链路。
上方M0离线浏览样本不包含Konachan，不伪造其产品离线支持；后续公开DOM投影只作契约回放，见下方记录。

`yandere-list.html`：2026-10-10 匿名读取
`https://yande.re/post?tags=rating%3Asafe&limit=3&page=1` 后裁剪生成。
只保留实际列表容器／图片 ID、独立 `Post.register(JSON)` 的上述白名单元数据和下一页链接；省略原站 UI、外部脚本与全部其他响应内容。
这是解析所需的脱敏结构夹具，不是完整原始页面。解析器不执行其中的脚本。
该网页样本 ID 为 1270237／1270233／1268663，与 API 列表样本集合不同；原因未核定，不能宣称两路径逐页等价。

`yandere-search-empty.html`：2026-10-11匿名读取专用不存在标签＋Safe的正常空搜索页面后裁剪；保留公共登录弹窗的无值password输入和明确空结果／分页结构，不含表单令牌或远端脚本。用于区分空搜索与真实登录／布局变化；实际双路径结果见[搜索验证](../../docs/validation/tag-search-2026-10-11.md)。

`yandere-lookup.html`：2026-10-12匿名按ID列表网页读取后裁剪的单图DOM与公开元数据白名单，省略完整页面、令牌及脚本。用于收藏／历史重开的精确身份、分级及可信预览验证；来源与限制见[记录](../../docs/validation/lookup-webpage-2026-10-12.md)。

`yandere-variants.json`／`yandere-variants.html`：2026-10-12匿名按ID API／网页读取后裁剪，保留现有公开字段与文件变体声明尺寸／格式／字节数。只保留受控预览URL，不包含高清变体URL或账号字段。用于区分正文／列表显示尺寸、双路径一致性和未知字段，见[记录](../../docs/validation/variants-2026-10-12.md)。

- `yandere-tag-types.html`：2026-10-12匿名Safe、tatekawa_mako查询的最小脱敏网页结构；保留一张图的既有基础元数据／受控preview URL及真实register_tags类型映射。已去除脚本、来源及非预览变体URL；不是完整网页快照，也不验证图片正文。覆盖artist与投稿者不同、circle未知类型保留。见[验证](../../docs/validation/tag-types-2026-10-12.md)。

- `yandere-api-v2.json`、`yandere-api-v2-page1.json`、`yandere-api-v2-page2.json`：2026-10-12匿名v2＋include_tags响应的最小脱敏样本，分别为画师图与Safe前两页。保留posts基础公开字段／受控preview URL及真实tags映射，不保留账号、来源或高清URL。旧v1夹具继续用于离线及历史契约测试，API路径测试会显式包装v2结构。见[记录](../../docs/validation/api-v2-2026-10-12.md)。

- `yandere-tag-page.html`、`yandere-tag-page-unicode.html`、`yandere-tag-page-empty.html`：2026-10-12普通／Unicode／空前缀的匿名标签页最小脱敏表格，保留真实表头、计数、标签／类型、相对公开链接；完整页面导航、登录弹窗与脚本已删除，#content容器沿用实际结构。见[记录](../../docs/validation/tag-webpage-2026-10-12.md)。

## 2026-11-02 统一Electron网页列表的公开DOM投影

- `desktop-yandere-tags.html`：本轮工具浏览器只读取得`https://yande.re/tag?name=tat*&limit=8&order=count`的8项公开表格最小投影，保留表头／计数／名称／类型／公开相对链接，省略百科、历史链接与行样式；首项tattoo计数25357。不含账号、表单、Cookie或脚本。用于真实Rust管道回放，不代替应用Electron会话／GUI验收；K本轮读取超时，不以Y投影充当K部署证据。

- `desktop-yandere-page-1.html`、`desktop-yandere-page-2.html`：工具浏览器只读访问`https://yande.re/post?limit=1&tags=rating%3Asafe`并点击其实际下一页；ID为1271964／1271871，下一页分别为2／3。
- `desktop-konachan-page-1.html`：只读访问`https://konachan.com/post?page=1&limit=1&tags=rating%3Asafe`；ID为410208，下一页为2。

只保存列表／分页容器、ID、公开基础元数据／preview URL与标签类型映射的最小投影；投稿者改为`public-sample`，不保留账号、creator ID、登录表单、Cookie、来源与不必要的高清声明，不保存图片正文或整页原文。投影经过新私有双向管道和原Provider／Resources回放；这是DOM契约证据，不是生产Electron角色、Rust图片正文或账号实测。Konachan产品offline模式仍未开放。证据见[本轮记录](../../docs/validation/desktop-webpages-2026-11-02.json)。

- `session-jpeg-synthetic.jpg`：2026-11-04使用项目隔离Pillow生成的8×8纯色RGB (32,64,96)、quality=80 JPEG，无第三方图片素材或源站正文。用于JPEG二进制反向流、Rust完整解码、查看与下载落盘管道回归。
