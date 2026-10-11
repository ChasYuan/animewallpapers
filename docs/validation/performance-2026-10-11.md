# M1-05 Release 离线滚动基线

日期：2026-10-11（Asia/Shanghai）。本次推进可复现测量工具与首个 Linux 实测，不冻结资源／启动预算，不勾选完整 M1-05。原始证据：[run1 JSON](performance-2026-10-11-run1.json)。

后续要求调整（2026-10-11）：用户确认120 Hz不强求且不作为优先级；下文保留采集时的历史标准与结果。高刷未通过不再是推进阻碍，不优先排查 rAF 限频；后续关注普通浏览流畅度、真实JPEG冷热缓存、资源预算与稳定性。

## 场景与环境

- CachyOS、Linux 7.2.9、KDE／Wayland、Desktop GPU；GTK 3.24.52、WebKitGTK／JSC 2.54.1。显示查询原文随 JSON 保存，设备 UUID 已替换。
- 当前实际模式 3840×2160 @160.00 Hz，缩放 1.5、VRR Never、HDR 关闭。未更改显示模式；本次不是 TODO 指定的 120／60 Hz 验收。
- `npm run build` 后执行 `npm run rust -- build --release --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test`；Cargo 确认 optimized Release。测量构建 SHA-256 为 `aee294e8c58fb1f2a6573ebfa8eab68846d183dd98a4a5c152b12209bfeb33f1`。
- `python3 scripts/measure_performance.py --output .tools/runtime/performance-2026-10-11-run1 --refresh-hz 160`。运行专属 XDG 数据／缓存／配置目录，进程级 `WEBKIT_DISABLE_DMABUF_RENDERER=1`，无源站网络、账号操作或宿主配置变更。
- 千条自绘 SVG 预览；静止 2 秒、6 秒从顶到底、6 秒返回顶部、稳定 2 秒。滚动按时间推进；每帧记录 rAF 时间戳和挂载／解码数量。测试构建才提供千条数据、脚本及有界测量 IPC，正常命令的分页上限不变。
- 本次实测网格视口 **677×167 CSS px**，DPR 1.5；只代表该窗口与 Shell 的实际可见面积，不能外推为全屏网格。场景运行期间保持窗口可见，隐藏则失败。

## 实际结果

场景退出 0、`passed: true`：千条元数据保留、挂载上限断言成立、回到顶部、稳定后挂载图片解码且无页面错误。这里只表示场景正确执行，不代表帧／资源预算通过。

| 阶段 | 帧间隔样本 | p50 | p95 | p99 | 最大 | 超过 160 Hz 周期 1.5 倍 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 静止 | 125 | 16 ms | 17 ms | 17 ms | 17 ms | 125 |
| 下滚 | 362 | 17 ms | 18 ms | 18 ms | 18 ms | 360 |
| 上滚 | 360 | 17 ms | 18 ms | 18 ms | 18 ms | 360 |
| 稳定 | 127 | 16 ms | 17 ms | 17 ms | 17 ms | 124 |

原始 rAF 时间戳保留在 JSON，统计使用 nearest-rank。当前 160 Hz 周期为 6.25 ms，rAF 实际约 16–18 ms，即静止时也只有约 60 次／秒回调节奏。**不能宣布高刷通过**。静止和滚动接近是后续排查 WebView／渲染路径的线索；本次没有证明限频根因，也不能推断更换框架或某个环境变量便能解决。

按 160 Hz 周期估算的缺失回调为静止 250、下滚 718、上滚 720、稳定 247；这些值不是合成器掉帧数。缺失回调估算采用 `max(0, floor(interval / budget + 0.5) - 1)`；后续实际呈现轨迹须独立采集。

进程树每 200ms 采样，共 75 次；最多 3 个进程。RSS 求和峰值 462,553,088 字节（441.1 MiB），PSS 求和峰值 320,548,864 字节（305.7 MiB），CPU p95 为单核的 67.6%。本次所有样本都读到完整 PSS；未把缺项当零。最大挂载 12 个卡片、最大已解码 6 张。`readyMs=166` 自 WebView `performance.timeOrigin` 起算；全场景墙钟约 16.6 秒，二者均不能作为完整应用冷启动时间。

采样跟踪根进程的多层后代，用 PID＋启动时刻区分进程身份；已见子进程重挂到其他父进程仍跟踪，PID 重用不混入。RSS 重复计算共享页；PSS 更适合比较，但 `/proc` 逐进程采样不原子，短命进程／瞬时峰值及退出进程最后一段 CPU 仍可能遗漏。CPU 可超过 100%（使用多个核）。每帧 DOM 检查与外部资源采样有测量开销，这些数值属于带仪器的测试构建。

## 验证、保留环境与后续

- 原有 89 项 Rust 离线测试、3 项网格与12 项预览测试、类型检查零错误／警告、全目标／全特性严格 Clippy、rustfmt、Vite 构建通过。
- 新增 6 项 Python 测试通过，覆盖分位数／空轨迹、规则与缺失回调、非法时间戳、带空格／括号的 stat 字段、多层进程树／无关进程排除、重挂后代／PID 重用／缺失 PSS。`npm run test:performance` 已纳入 CI；本次未查询或宣称远端 CI 已通过。
- 本机测量 Release WebView 场景通过；随后重新构建普通 Linux 原生 Release，正常产物不含测量命令和自动退出脚本。没有 Flatpak／GNOME／Mac 构建或实机结果。
- 无新增依赖、全局安装或共享环境修改。保留 `.tools/runtime/performance-2026-10-11-run1/` 的 `report.json`、`webview.log`、`measured-release`（此次测量二进制副本）和 `runtime/{cache,data,config}` 以便复核；目录已由 `.tools/` 忽略。清理先确认归属，只删除此专属测量目录，不处理用户常规应用数据或共享缓存。重复测量须使用全新输出目录，已有目录会被拒绝。

下一步排查静止 rAF 约 60 Hz 的原因，取得实际呈现轨迹；随后用真正的 120／60 Hz 模式、更大视口、真实一站 JPEG 冷／热缓存、慢网／解析及下载竞争、长期场景补齐预算。真实 CDN／磁盘缓存性能、完整启动、下载竞争、30 分钟稳定性及跨平台均未由本次覆盖；M1-03／04／05 保持部分完成。
