# M0 脱敏读取样本

`yandere-safe.json`：2026-10-10 通过本机匿名 HTTPS GET
`https://yande.re/post.json?limit=3&tags=rating%3Asafe` 获取；仅保留图片标识、尺寸、投稿者、总分、分级、标签和预览 URL。
不包含 Cookie、账号状态或认证数据。当前三条均为 Safe，不能证明 All／Questionable／Explicit 查询已实测。

离线预览由本项目代码绘制 SVG，不保存或分发源站图片素材。离线重放仍经过同一 Rust 解析与资源协议链路。
Konachan 没有成功样本，不伪造其离线支持。

`yandere-list.html`：2026-10-10 匿名读取
`https://yande.re/post?tags=rating%3Asafe&limit=3&page=1` 后裁剪生成。
只保留实际列表容器／图片 ID、独立 `Post.register(JSON)` 的上述白名单元数据和下一页链接；省略原站 UI、外部脚本与全部其他响应内容。
这是解析所需的脱敏结构夹具，不是完整原始页面。解析器不执行其中的脚本。
该网页样本 ID 为 1270237／1270233／1268663，与 API 列表样本集合不同；原因未核定，不能宣称两路径逐页等价。

`yandere-search-empty.html`：2026-10-11匿名读取专用不存在标签＋Safe的正常空搜索页面后裁剪；保留公共登录弹窗的无值password输入和明确空结果／分页结构，不含表单令牌或远端脚本。用于区分空搜索与真实登录／布局变化；实际双路径结果见[搜索验证](../../docs/validation/tag-search-2026-10-11.md)。
