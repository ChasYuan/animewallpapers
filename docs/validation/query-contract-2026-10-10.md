# M1-01 结构化查询契约

日期：2026-10-10。环境：项目 Rust 1.99.0、Node 26.11.1，KDE／Wayland WebView；无新增依赖或迁移。

## 已实现

`src-tauri/src/core/query.rs` 定义 Rust SearchSpec，`src/lib/contracts.ts` 对应输入 DTO，现有 App 使用该类型构造列表输入。旧的 site／rating／page／limit 四字段输入兼容，新增字段缺省为最新列表；API 和网页 URL 构造、解析及路由统一检查能力。

| 字段 | 当前模型和输入约束 |
| --- | --- |
| tags／excludedTags | 合计最多 20 条，每条最多 128 UTF-8 字节；字面标签，禁止空白、控制字符、元标签、通配／操作符；包含与排除冲突拒绝 |
| width／height | 可选上下界，非空范围，1–100,000，最小值不大于最大值 |
| aspectRatio | 有限数值上下界，0.01–100，非空范围且顺序有效 |
| aggregateScore | 整数上下界，±1,000,000,000；与个人评分分开 |
| sort／direction | 最新／总分／像素面积／比例，升序／降序；未将 Vote 当作总分 |
| discovery | 最新列表、随机换批、滚动 24 小时、日／周／月及结构化日期 |
| page／limit | page 1–1000、limit 1–48；随机／热门模式只允许第一页，不能套普通分页或混入普通排序 |

以上数字是客户端候选输入预算，不是源站支持范围。日期验证真实日历及闰年，年份为 1970–9999；站点时区和热门端点契约尚未确定。尚不支持原始查询字符串解析，字面标签约束不代表源站完整标签语法；后续 M2 核查原始输入／元标签时必须保持独立分级约束。

规范化排序并去重标签，不改变大小写、站点、分级或分页。结构及嵌套对象拒绝未知字段；无参数的 discovery 分支也使用严格结构，避免额外参数被静默忽略。查询在 `list_posts` 改变代次／资源状态前完成规范化及能力校验。

当前仅最新列表＋分级通过部署验收，所有新增筛选保持未启用，返回 `query_unverified`。此错误不触发网页回退；无效范围／标签返回 `invalid_input`。API、网页、离线解析不能悄悄丢弃条件并返回普通列表。未来按站点／能力实测后逐项启用；当前统一限制不能替代完整 SiteCapabilities 矩阵。

## 验证结果

- 新增 8 项查询契约测试通过，总计 42 项 Rust 离线测试通过；覆盖旧输入默认／序列化往返、规范化、标签注入／冲突、范围边界、日期／闰年、单批分页、嵌套未知字段，以及两站／三种连接的请求前拒绝。
- TypeScript 检查 0 错误／警告，3 项网格测试、Vite、rustfmt、全目标／全特性严格 Clippy 通过；Linux 原生 Release 构建通过。
- KDE WebView 的 `ANIMEWALLPAPER_SMOKE=query` 验证真实 IPC：元标签与反向范围返回 invalid_input；合法标签／总分排序返回 query_unverified；当前离线列表及 3 张预览正常，冒烟通过。仍使用当前进程 NVIDIA 兼容变量，专用 XDG 目录沿用 `.tools/runtime/storage-m1-PJJsMN`。
- 本轮没有真实源站新增查询、账号操作、高刷或跨平台运行验证；API／HTML 既有脱敏样本与分页检查通过不能证明新增过滤在源站生效。

可重复检查：

```bash
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run check
npm run test:grid
npm run tauri -- build --no-bundle -- --locked --offline
```

GUI 测试需在普通测试之后执行 `npm run build` 与 `npm run rust -- build --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test`，再使用 `ANIMEWALLPAPER_SMOKE=query` 启动该 debug 二进制；运行方法和专用 XDG 变量沿用存储验证记录。

## 后续边界

本轮只完成 M1-01 查询部分。图片变体／完整能力矩阵、统一任务 ID／代次与事件 DTO 尚待补齐；列表现有代次保护仍工作。搜索／排序／热门／随机的实际 provider 映射、UI 和查询保存恢复留在 M2，性能／预览调度继续按 M1-03～M1-05 推进。M1-01 保持未勾选。
