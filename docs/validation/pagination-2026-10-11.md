# M2-01 分页可靠性

日期：2026-10-11（Asia/Shanghai）。接续基础标签搜索，保持现有站点、分级和读取能力范围。

## 行为与边界

- `src/lib/pagination.ts` 在同一查询中按 `(site, post_id)` 去除页内及已访问前页的重复，保持源站顺序，使用当前响应的预览标识；不复用旧代次的 Post 或租约。
- 每个真实页最多48条、最多1000页，身份记录最多48,000项；离线千条性能夹具只处理当前页，不积累分页历史。此数量上限不是实测内存预算。
- 返回／刷新当前页成功后替换该页记录、移除后页快照，避免旧响应抑制刷新后的图片；失败不提交历史。重开搜索、站点、分级、数据模式或连接方式时清空身份记录。
- 接受响应前检查当前请求代次、页码、数据模式、固定读取路径、图片站点及合法ID。迟到或重复完成不提交；契约不匹配显示错误，不开放下一页。
- 分页失败后停在失败页，清理失效预览；“刷新”重试同页，“上一页”返回前页。禁止继续跳过失败页。部分重复显示隐藏数量；全重复页显示独立提示，不当作空搜索或末页。
- 下一页依据源站 `hasNext` 和去重前数量：明确false停止，true可继续；API未知标志且正文非空时可继续，即使显示结果全部重复。1000页上限明确提示，防止请求第1001页。

这是客户端的已访问页去重，无法恢复源站动态插入／删除造成的漏项，也不宣称建立一致快照。查询持久化、Konachan完整读取及双平台验收保持未完成。

## 自动检查

- 新增8项分页测试：身份／顺序／当前token、重复页／空页／明确末页、返回／刷新、新查询／站点隔离、异步迟到、失败重试及契约拒绝、1000页遍历边界、离线千条原型。
- 与4项网格、3项搜索、12项预览测试合计27项前端测试通过；6项Python性能脚本测试通过。
- Svelte类型检查零错误／警告，Vite构建、Rust格式检查、全目标／全特性严格Clippy及脚本语法检查通过。
- Rust离线96项测试（77单元、9账号模拟、10查询契约）通过；最终测试专用分支在全特性配置下另行运行相同96项并通过。
- 最终普通Linux原生Release构建通过，产物 `.tools/target/release/anime-wallpaper` 已重建且不含测试特性；未生成Flatpak或Mac安装包。
- 分页测试加入现有Linux／macOS CI工作流；本轮未推送或查询远端CI，不能视为远端已通过。

复现：`npm run test:pagination`。其他检查沿用README现有命令，无新增依赖。

## KDE WebView 验证

使用优化Release测试构建、真实Tauri IPC与受控资源、当前进程 `WEBKIT_DISABLE_DMABUF_RENDERER=1`。专属运行目录为 `.tools/runtime/pagination-2026-10-11/{cache,data,config}`。

测试构建仅在显式 `ANIMEWALLPAPER_SMOKE=pagination` 时由Rust重放三条离线元数据：第一页A／B／A；第二页首次返回模拟网络错误，重试返回B／A／B；第三页C／B并标记末页。所有预览用自绘SVG占位，不调用源站或CDN。生产构建不包含夹具分支或冒烟脚本。

真实UI依次验证第一页去重、第二页失败禁止继续、刷新同页重试、全重复页可继续、第三页只显示C且禁止下一页、返回第二／第一页、切回离线重置并重新解码3张。最终报告：

```json
{"passed":true,"mode":"offline","posts":3,"decoded":3,"stage":"complete","alert":"","connection":"offline"}
```

既有 `ANIMEWALLPAPER_SMOKE=grid` 千条网格回归另行通过（最终6张挂载／解码），覆盖虚拟化、优先级、租约释放、缩放与返回锚点。

首次冒烟尝试通过脚本替换IPC响应，但替换未生效，走了普通实时匿名读取，报告在 `pagination-first` 失败；该结果不作为模拟或源站契约证据。随后移除脚本替换，改用上述Rust测试分支并重测通过。未使用凭据或执行源站写操作。

复现先执行：

```bash
npm run build
npm run rust -- build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
```

启动时将三个XDG变量分别指向上述专属目录，并设置 `WEBKIT_DISABLE_DMABUF_RENDERER=1 ANIMEWALLPAPER_SMOKE=pagination`。同一测试进程只在首次请求第二页时模拟失败；重测需要重新启动。普通开发／交付产物使用 `npm run tauri -- build --no-bundle -- --locked --offline` 重建，避免遗留测试特性。

本轮无宿主依赖安装或系统配置修改；保留上述项目运行目录供复核，清理时仅处理确认属于本项目的目录。Flatpak、GNOME、Mac、真实分页完整性和性能预算未新增验收。
# 2026-10-27 主列表明确操作后的焦点追加

- 范围：M2-01／09，明确翻页／刷新成功定位首图，全重复页／有效空页定位对应提示，停止及取消回执失败定位停止／错误；主动移焦、打开弹窗、新查询换代与销毁优先。设置变化及后台读取不新增主动定位。
- 类型检查0错误／0警告，分页／面板／主列表焦点共16项及检查调度4项通过；桌面工具37项通过（既有sqlite ResourceWarning保留）。原生用debug smoke，不改普通Release d0ab与旧阶段包。
- 审批后桌面unlocked、窗口实际visible；独立XDG两批通过：`.tools/runtime/search-actions-2026-10-27-focus-a/proof.json`（26项，19次请求／4次取消）与`.tools/runtime/pagination-2026-10-27-focus-a/proof.json`（首次第二页故障、重试全重复页、第三页末页、前后页与离线返回）。同一程序`486297d0d4a1cf941978456fd05ef5a7c67dbbc238af8446c449fb5716b114a9`；源码副本及摘要在各自implementation／proof内。
- 两批SQLite完整性及外键通过，保存规则／下载／本地收藏／账号镜像／同步记录最终均0；无源站请求或日常数据修改。合成事件不替代实体键盘、输入法、真实动态源站或跨平台验收。

## 2026-10-27 等待读取时的键盘取消入口

明确翻页／刷新进入慢请求时，布局完成后定位“停止读取”；快速完成、主动输入或打开弹窗优先。27项search-actions原生与17项分页／焦点、类型0错误警告、37项工具通过。原件与来源：`.tools/runtime/search-actions-2026-10-27-pending-focus-a/proof.json`，debug smoke `f54921b4224537cb5f731ef56e038b28a7274b80ccfbcbc691fa08fe68346bac`。合成事件／独立离线XDG，不替代实体键盘或真实源站；普通Release未改。

## 2026-10-27 应用规则／查询历史后的结果落点

原生反例在查询已成功应用为tattoo后仍无法定位首图，报告停在history-apply-focus，已保留`.tools/runtime/search-actions-2026-10-27-apply-red/report.json`。修复后规则／查询历史应用复用明确读取的等待／结果焦点，尊重主动移焦与代次。41项原生流程通过，24次读取／4次取消，规则创建、应用和清理均走真实本地Storage；原件与来源`.tools/runtime/search-actions-2026-10-27-apply-green/proof.json`。类型0错误警告、17项分页／焦点及13项保存搜索通过。附带关闭桌面工具导入审计夹具的SQLite连接，37项工具在ResourceWarning设为错误时通过；此前告警为该测试夹具，未据此宣称所有工具无资源问题。仅debug smoke／独立XDG，无源站或实体输入验收，普通Release保留。
