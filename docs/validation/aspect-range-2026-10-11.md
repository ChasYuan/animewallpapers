# yande.re 站点比例范围筛选（2026-10-11）

任务：M2-02／M2-08部分。新增最小／最大站点比例，支持单边、闭区间与相等值；输入0.01～100、最多三位小数，留空不限，最小不得大于最大。比例按图片宽÷高四舍五入到三位小数，与标签／总分／尺寸一起应用。界面明确站点规则，无新依赖、迁移、账号或源站写入。

## 契约依据与精度

本机匿名HTTPS读取[官方帮助](https://yande.re/help/cheatsheet)200，帮助给出ratio:16:9示例。Moebooru上游[查询解析](https://raw.githubusercontent.com/moebooru/moebooru/master/app/models/tag/parse_methods.rb)parse_cast的rational分支取三位小数，[SQL生成](https://raw.githubusercontent.com/moebooru/moebooru/master/app/models/post/sql_methods.rb)对ratio字段比较；上游只是线索，目标站点另行验证。

实测两路径ratio:1.778均返回4000×2250、3840×2160，真实宽÷高为16÷9，三位小数为1.778；ratio:1.778..也返回这些图片。API ratio:..0.667含2516×3772，精确值略大于0.667，三位小数仍0.667。因此不能把站点ratio范围宣称为精确宽高比范围。实现明确采用站点三位小数含义，不静默吞掉超精度输入。

比例范围采用u64整数四舍五入：单位值为(宽×2000＋高)÷(高×2)，避免浮点除法误差；十进制输入从字符串转千分单位，Rust与UI均拒绝多于三位小数。u32最大尺寸的中间值在u64范围内。真实结果超出这一定义的范围报aspect_contract，离线只筛已有样本；正尺寸／排除flash、分级和资源校验仍执行。

比例筛选与宽高比排序分别验收：既有排序仍以u64交叉乘积精确比较，未放宽精度或启用升序。组合查询每个轴只生成一组宽高条件；比例自身启用时，默认正宽高并排除flash。换站点清除条件，Konachan界面禁用且Rust请求／保存前拒绝。

## 部署证据

固定源站、禁重定向、Safe／limit3／2MiB上限，仅解析HTML独立JSON注册数据，不执行远端脚本。[脱敏JSON](aspect-range-source-2026-10-11.json)20条全200：两路径0.5..2各2页、1.5..、..0.7、相等1、相等100空结果、1.77..1.78及三位小数边界补读。保留withinExactBounds反例与withinRoundedBounds核验，全部符合三位小数范围。公开[API样本](../../src-tauri/fixtures/yandere-aspect-range.json)3条／8个字段，无原始网页或完整响应。

| 0.5..2／Safe | ID与宽×高 |
| --- | --- |
| API第1页 | 1270267：4634×7000；1270265：3059×4258；1270257：2480×3508 |
| API第2页 | 1270255：2894×3356；1270253：2047×2894；1270252：4000×2211 |
| 网页第1页 | 1270267：4634×7000；1270265：3059×4258；1270253：2047×2894 |
| 网页第2页 | 1270252：4000×2211；1270018：1070×2014；1270064：2047×2894 |

集合和默认顺序仍不同，当前分页去重不能找回动态源站漏项或提供全站稳定快照。

## 验证

项目Node26.11.1／npm12.2.0／Rust1.99.0，Linux x86_64、KDE Wayland、系统WebKitGTK。

- Rust174项通过（135单元、9账号模拟、30查询契约）。新增4项覆盖输入精度／千分单位、双路径组合与无重复轴约束、Konachan与比例升序拒绝、真实最小样本、三位舍入端点／越界／u32极值／空结果、离线组合及Flash排除。首轮Flash用例同时触发其他记录比例越界，缩为单图后30项查询复验通过，生产校验未放宽。保存CRUD／独立数据库重开增加比例断言，未开放条件回归改用随机发现。
- 前端50项与性能脚本6项通过；新增3项比例解析／错误边界／文案和1项范围复制恢复测试。Svelte零错误／警告、Vite、JS语法、fmt与全目标全特性严格Clippy通过。
- KDE aspect-range-save与独立进程aspect-range-restore通过：最小1.5为1图、最大0.7为1图、相等1.778命中4000×2250、相等100为有效空结果；非法2..0.5同时改标签／总分不污染原查询。0.5..2、宽2400..4000、高2000..4100、总分3..11及tattoo为2图，命名保存／清除／固定入口恢复后清标签为3图，重启保留范围／输入／保存定义。最终各passed:true／3卡片／3解码。

- KDE aspect-range-api／aspect-range-webpage均通过：实际Rust IPC闭区间前两页、单边、正方形、1.778等值／下限、0.667上限和极大等值空结果；Safe／路径／正尺寸／无Flash／三位比例范围，网页下一页和首页3张受控预览decode并释放租约。最终各passed:true／3卡片／3解码；主网格保持离线，真实链路由专项IPC验证，不声明实时UI全流程。

冒烟使用custom-protocol,smoke-test Release（16.96秒），WEBKIT_DISABLE_DMABUF_RENDERER=1、timeout45s。保存目录.tools/runtime/aspect-range-2026-10-11/{cache,data,config}，真实API目录.tools/runtime/aspect-api-2026-10-11/{cache,data,config}，网页目录.tools/runtime/aspect-webpage-2026-10-11/{cache,data,config}，分别隔离并已忽略，不访问用户业务数据。

## 限制

普通Release `npm run tauri -- build --no-bundle -- --locked --offline`通过（Rust构建15.18秒），产物`.tools/target/release/anime-wallpaper`，已关闭smoke-test特性。最终fmt、JS语法、diff、本轮文档链接、20条证据三位小数边界与精确比例反例、公开样本字段检查通过；临时探针已清理，隔离运行目录保留供复核。尚未打包AppImage。

真实范围覆盖仅Safe无用户标签、默认排序和上述条件。标签／总分／尺寸／其他排序组合主要为URL与离线UI证据，其他分级、长分页、真实自动回退、Konachan、GNOME／Mac、AppImage及完整性能待验。站点范围是三位小数语义，精确比例范围仍未交付；宽高比升序仍禁用，不宣称排序双方向完成。标签补全和双站仍缺，M2-02保持未勾选。未提交、推送或发布。
