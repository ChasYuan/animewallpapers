# M1-04 虚拟网格原型

日期：2026-10-10。本机 KDE／Wayland、WebKitGTK，Rust 1.99.0、Node 26.11.1；使用既有项目环境及锁文件，无新增依赖。

## 实现

`src/lib/VirtualGrid.svelte` 按容器宽度计算列数，只挂载可见行和上下各一行预留。卡片高 264 CSS px，行距 10 px、最小卡宽 190 px；完整滚动高度用占位维持，图片仍使用现有受控预览协议、懒加载与异步解码。

滚动更新按 animation frame 合并；ResizeObserver 改变列数时保留原首行图片所在行及行内偏移。替换查询／页面数据重置滚动窗口和失败状态；组件销毁断开 observer 并取消待处理 frame。离屏卡片和图片 DOM 卸载，不随累计滚动保留节点。网格提供方向键、PageUp／PageDown、Home／End 滚动，以及行／列辅助信息。

正常数据窗口仍为每页 24 条，IPC 上限仍为 48。千条元数据只由 `smoke-test` 特性与 `ANIMEWALLPAPER_SMOKE=grid` 同时启用的 Rust 测试路径提供，生成项目自绘 SVG，不增加源站请求；普通 Release 不包含该路径。

## 验证

- `npm run test:grid`：3 项测试通过，穷举千条数据的多列数、多视口高度与滚动位置；验证可见覆盖、挂载量上界、末行／空列表／越界滚动与缩放锚点。
- `npm run check`：0 错误／警告；Vite 构建、rustfmt、全目标／全特性严格 Clippy 通过。
- 27 项 Rust 离线测试通过；Linux 原生 Release 构建通过，产物 `.tools/target/release/anime-wallpaper`。
- KDE 真实 WebView 千条模式：末尾图片出现、首条离屏卸载、挂载量有界、窄容器缩放锚点、恢复列数与刷新回到顶部通过；最终 6 个挂载预览均解码。真实 yande.re Safe API 与网页列表的首批预览回归通过，两种模式最终均挂载 6 个卡片、4 个预览已解码；最终网页脚本还断言元数据总数为 24。这不是全部 24 个预览同时解码的证据。

首次 GUI 运行超时且没有冒烟报告。后续普通 Rust 测试构建覆盖了启用冒烟特性的 debug 可执行文件；重新构建测试特性后测试通过。因此必须在普通检查之后重新构建冒烟二进制，再执行以下运行命令，不能将普通二进制启动当作冒烟通过。

```bash
npm run test:grid
npm run check
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run build
npm run rust -- build --locked --offline --manifest-path src-tauri/Cargo.toml --features custom-protocol,smoke-test
ANIMEWALLPAPER_SMOKE=grid WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  XDG_CACHE_HOME="$PWD/.tools/runtime/cache" \
  XDG_DATA_HOME="$PWD/.tools/runtime/data" \
  XDG_CONFIG_HOME="$PWD/.tools/runtime/config" \
  timeout 60s .tools/target/debug/anime-wallpaper
```

`offline` 验证原有三条样本，`live` 使用匿名 API，`webpage` 使用网页；GUI 操作需当前环境授权。模拟报告中的 posts 是当前挂载卡片数，千条模式另断言总元数据为 1000，实时模式断言总数为 24，不把挂载量当作总返回量。

## 未完成项

此轮验证几何、DOM 和功能链路，没有帧轨迹／进程树资源测量，不宣称 120 Hz 或 60 Hz 性能达标。显示尺寸匹配预览、分批 decode 调度、离屏传输的逐资源取消、完整缓存／后台竞争、页面生命周期长期压力测试尚待后续 M1；Rust 仍只缓存当前有限页。M1-04 保持部分完成，Flatpak／GNOME／Mac 验收不变。
