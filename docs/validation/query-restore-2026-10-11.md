# M1-02／M2-01 最近查询保存与恢复

日期：2026-10-11（Asia/Shanghai）。本轮接续现有分页改动，没有新增源站能力、依赖、宿主配置或远端写入。

## 行为与边界

业务库迁移 `004-last-search.sql` 将版本升级到4，在设置中保存一条最多8192字符的结构化 SearchSpec。Rust 使用既有专用存储线程与32项有界队列；保存前规范化、校验输入及当前可执行能力，不接受任意URL、路径或未知字段。保存只更新查询字段，分级与显示字段保持独立。

UI仅在分页响应通过当前代次与契约检查后保存成功查询，有效空结果也保存。未提交草稿、非法输入、失败与迟到响应不会触发保存。保存失败独立提示，当前结果仍可使用。设置读取失败时暂停自动查询保存，防止默认列表覆盖损坏记录；原设置错误继续显示。

恢复站点与包含／排除标签，从第一页重新请求，不保存Post、预览标识、滚动位置或旧分页快照。全局分级优先于查询中的旧分级。数据模式仍默认离线，读取方式仍默认自动；用户主动切换实时后沿用恢复的标签。离线结果只来自三条夹具，无法反映实时查询的完整结果。

这是单条最近成功查询恢复。多条命名搜索、增删改／排序、首页固定规则、历史和完整备份导出仍待实现；M1-02／M2-01保持部分完成，M2-08未完成。

## 验证

- 新增4项Rust测试：查询规范化及关闭重开／第一页／全局分级；非法及未验证条件不覆盖旧记录、空查询清除标签；版本3升级保留显示／分级／收藏且幂等；损坏JSON保留并报错、长度约束；专用线程查询与分级独立。上述场景合并在4项测试中。
- Rust离线100项通过（81单元、9账号模拟、10查询契约）。全目标／全特性严格Clippy、rustfmt、Svelte检查零错误／警告、Vite构建、脚本语法与差异空白检查通过。
- 4项网格、3项搜索、8项分页、12项预览，共27项前端测试通过；6项Python性能脚本测试通过。
- KDE／Wayland优化Release测试构建，真实Tauri IPC、DOM与受控SVG解码。进程级 `WEBKIT_DISABLE_DMABUF_RENDERER=1`，无源站／CDN访问。
- `query-save` 在新目录搜索 `tattoo -genshin_impact`，验证仅图片1270237出现；无效 `rating:explicit` 不覆盖最近查询，随后独立分级切Safe。最终 `passed:true, posts:1, decoded:1, stage:complete`。
- `query-restore` 使用同一目录的另一进程，验证搜索框、标签、Safe、第一页、离线模式与图片1270237恢复。最终同上。
- `grid` 使用另一专属目录，既有千条网格、可见优先／离屏释放／缩放锚点／查看返回与分批显示回归通过：`passed:true, posts:6, decoded:6, stage:complete`。

复现先运行README的离线检查，然后：

```bash
npm run build
npm run rust -- build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
```

项目专属目录 `.tools/runtime/query-2026-10-11/{cache,data,config}` 分别供三个XDG路径；依次设置 `ANIMEWALLPAPER_SMOKE=query-save`、`query-restore` 启动二进制。保存测试需要全新数据库，恢复测试复用保存目录。网格回归目录为 `.tools/runtime/query-regression-2026-10-11/{cache,data,config}`。保留目录供复核，均由`.tools/`忽略；只清理确认属于本项目的目录。

最后用 `npm run tauri -- build --no-bundle -- --locked --offline` 重建普通Linux原生Release，避免留下测试特性。该产物不是AppImage；GNOME／Mac、真实双站、性能预算及远端CI本轮未新增验证。未提交、推送或发布。
