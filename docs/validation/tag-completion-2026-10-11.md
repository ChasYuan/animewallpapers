# yande.re API标签补全（2026-10-11）

任务：M2-02／M2-05部分。搜索框支持至少两个字符的字面前缀、300毫秒防抖、最多八项；包含与排除标签、光标中间替换整项、Unicode名称。上下键循环选择，Enter选择候选，再次提交搜索；Esc／失焦取消。点击仅修改草稿，不保存／提交查询，提交沿用当前全局分级及总分／尺寸／站点比例条件。现有最多两标签限制仍有效。

## 源站契约

匿名HTTPS九条查询均200，禁重定向、limit8／order=count、512KiB探测上限，见[脱敏证据](tag-completion-source-2026-10-11.json)与[八行最小样本](../../src-tauri/fixtures/yandere-tag-completion.json)。不保存完整网页、账号或Cookie。

[官方帮助](https://yande.re/help/api)本机读取200（Web工具404），记录name_pattern与类型映射；前者与实际部署不符。[上游控制器](https://raw.githubusercontent.com/moebooru/moebooru/master/app/controllers/tag_controller.rb)支持name的星号查询，符合实测。

| 参数 | 实测结果／实现选择 |
| --- | --- |
| name_pattern=tat*／不存在前缀* | 都返回相同全局热门八项，被部署忽略；禁止采用 |
| name=tattoo | 含tattoo／taboo_tattoo等，是包含匹配，不能称为精确匹配 |
| name=tat* | 八项全部tat前缀，count降序；生产采用 |
| name=fortune×* | fortune×world；Unicode可用 |
| name=tate_no* | tate_no_yuusha_no_nariagari；下划线可用 |
| name=zzzz_contract_no_tag* | 有效空数组 |

已验证类型0一般／1画师／3作品／4角色来自官方映射与真实响应。未知类型保留数值、显示类型未确认；不把投稿者当画师，不改变图片详情标签类型。count显示全站总数并说明与当前分级无关。

## 资源与取消

HTTP全部由Rust共享客户端发起，URL固定源站，拒绝任意URL／未知IPC字段。前缀最多128UTF-8字节、名称按已有字面标签规则校验；响应最多八项／64KiB，八秒超时，有两个请求额度，有界阻塞解析。拒绝非前缀名称、重复ID／名称、count乱序、无效字段、HTML与超界；错误不会显示为空搜索。

独立单调代次与watch取消：更新／清空／失焦／模式变化／销毁取消旧请求；较低代次的迟到IPC不能取消新请求。取消后解析若已经开始仍持有额度直到完成，不占用UI线程。前端也核对代次，迟到结果／错误不覆盖新输入；标签补全不撤销图片预览租约。没有候选缓存／账号存储／数据库迁移／新增依赖。

离线仅提取三条脱敏图片样本中的标签，类型／全站数量未知，不假造别名或源站热度。实时网页模式明确提示补全尚未验证，可手动输入；Auto在补全中只使用API，不执行网页回退。

## 验证

Node26.11.1／npm12.2.0／Rust1.99.0，Linux x86_64／KDE Wayland／系统WebKitGTK。

- Rust179项通过：140单元、9账号模拟、30查询契约。新增5项覆盖固定URL／字面前缀、Unicode、真实样本、空数组与错误形状、忽略参数／非法名称／重复／乱序／超界／缺字段／未知类型、离线未知元数据、取消及迟到IPC、请求额度和未验证路径禁用。
- 前端57项通过（补全新增7项）：光标／排除／Unicode插入、冲突与草稿代次、300毫秒防抖、迟到结果／错误、模式／站点／销毁隔离、失败恢复、上下键首尾循环。既有50项回归与性能脚本6项通过。
- Svelte零错误／警告、Vite、fmt、全目标全特性严格Clippy、冒烟JS语法检查通过。无emit的TypeScript配置允许.ts扩展，前端和Node直接测试共用同一实现；CI增加test:completion。
- KDE tag-completion通过：离线tat只返回tattoo，类型／数量未知；方向键／Enter选择后主网格和已保存查询不变；提交包含为2图、排除为1图；快速换sei只显示seifuku，Esc关闭；恢复空查询3图且3张预览解码成功。
- KDE tag-completion-api通过：实际Rust IPC读取tat／fortune×／tate_no／不存在前缀并校验数量／前缀／顺序；主UI切为Safe实时模式，tat展示八个真实候选和类型，上下键首尾循环、点击只改草稿；切网页模式显示未验证且无候选。最后回到离线并重跑包含／排除流程，报告passed=true、posts=3、decoded=3、无alert。报告mode=offline是最终状态，实时补全检查在同一脚本此前完成。
- 最终同时运行两个KDE窗口时，离线流程通过，API流程在切回离线候选阶段回执passed=false（stage=tag-completion-offline-candidate，无alert）；同一版本增加细分阶段后单独运行API全流程通过。窗口焦点干扰是可能原因，未确认根因；不把失败删除或当成源站空结果。
- 首次KDE运行因遗漏测试模式注册未注入脚本、45秒退出124；补齐smoke-test模式白名单后通过。类型检查首轮发现Svelte变量名与rune冲突、Node直接测试不支持参数属性及.ts导入配置问题，均修复后复验。生产校验没有放宽。

GUI独立数据在.tools/runtime/tag-completion-2026-10-11和tag-completion-api-2026-10-11，无日常用户数据改动；保留供后续开发。最终生成关闭smoke-test特性的普通Release可执行文件.tools/target/release/anime-wallpaper；不代表AppImage发行或平台验收。

## 限制

网页标签补全、别名、更广泛前缀／分类、独立标签页／详情类型、Konachan、GNOME／Mac、AppImage及完整性能尚未验收。候选数量是全站元数据，搜索结果才按分级筛选；实体键盘／屏幕阅读器仍待验。M2-02／M2-05保持未勾选，无真实账号或源站写入、提交或推送。
