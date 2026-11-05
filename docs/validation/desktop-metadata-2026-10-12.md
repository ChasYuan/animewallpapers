# 2026-10-12 桌面可见性诊断与独立真实 IPC 验证

同日后续只读诊断确认当前 KDE `org.freedesktop.ScreenSaver.GetActive=true`，明确存在锁屏阻碍；不能据前述 hidden 报告断言应用渲染故障，也未证明解锁后一定恢复。新增前置检查与独立真实缓存验证见[后续记录](preview-cache-live-2026-10-12.md)。本文件原始结果及可见交互未通过状态保留。

范围：M1-01／M2-02／M2-03／M2-10。Linux KDE Wayland，现有 Xwayland `DISPLAY=:0`，Tauri 2.12.2 Release；仅测试进程使用 `GDK_BACKEND=x11`、`WEBKIT_DISABLE_DMABUF_RENDERER=1`，不修改桌面配置、不安装系统工具。测试数据、缓存和配置隔离在 `.tools/runtime/desktop-x11-2026-10-12/`。

## 可见性结果：未通过

原变体交互场景在切换 X11 后仍失败：离线三图已加载，页面 `hidden`，正常动画帧发布未完成。加入仅 smoke-test 构建使用的原生窗口诊断后，启动读取为 `visible=Ok(true) minimized=Ok(true) focused=Ok(false)`；`show`、`unminimize`、`set_focus` 均返回成功，但再次运行仍报告 hidden。调用成功不证明窗口实际恢复或页面可见；最小化与隐藏之间的根因尚未确定。

两次结果均为 `passed=false posts=3 decoded=0 stage=offline-images-hidden-images3-loaded3-failed0`。没有绕过生产预览的动画帧发布流程。查看页变体展开／标签类型展示／补全键盘交互／系统浏览器打开仍待可见窗口复验。

## 独立真实请求→解析→IPC：通过

新增 [验证脚本](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/scripts/webview-metadata-smoke.js)，用 `ANIMEWALLPAPER_SMOKE=metadata-live` 注入；独立使用 `Image.decode()` 校验预览正文，不操作查看页，也不声称通过网格渲染。命令：

```sh
npm run tauri -- build --no-bundle --features smoke-test -- --locked --offline
# 将二进制复制到上述 runtime 目录后，在独立 XDG 数据／缓存／配置目录下运行：
GDK_BACKEND=x11 WEBKIT_DISABLE_DMABUF_RENDERER=1 ANIMEWALLPAPER_SMOKE=metadata-live timeout 150s .tools/runtime/desktop-x11-2026-10-12/anime-wallpaper-smoke
```

实际运行设置了该目录下 metadata/cache、metadata/data、metadata/config 三个 XDG 路径；需要当前桌面与匿名网络访问。

- API／网页／自动各读取图片 1270237、1262252，共 6 次真实单图读取和预览解码；自动实际走 API，全部无回退。
- 校验 1270237 的四种变体声明尺寸／字节数／PNG 格式、HTTPS 来源和 tattoo 一般标签；校验 1262252 的 tatekawa_mako 画师、palette_qualia circle 与投稿者 moonian 分离。
- 三种偏好各验证不存在 ID 返回 post_unavailable；切换 Explicit 后，各验证 Safe 图片被隐藏。最终恢复原分级。
- 三种偏好各验证 tat、fortune×、不存在前缀，共 9 次真实标签读取：最多八项、前缀和数量降序、画师类型、Unicode 及正常空结果；返回实际路径和空回退标识。
- 预览租约逐个释放；完成后取消单图请求。没有账号认证、收藏／评分源站写入、收藏／历史记录写入、高清文件读取或系统浏览器打开。

进程退出 0，脱敏回执：

```json
{"passed":true,"mode":"live","posts":6,"decoded":6,"stage":"metadata-live-complete","alert":"","connection":"metadata-only"}
```

## 其他验证及边界

新脚本 Node 语法检查、Rust 格式检查、全目标／全特性 Clippy（警告视为错误）、smoke Release 和正常 Release 构建通过；正常 Release 重建后不包含 smoke 注入。既有 203 项 Rust 测试未在本轮重复执行，本轮仅改变测试构建的窗口诊断／场景注入与新增验证脚本。

真实 API 故障→网页回退仍仅模拟；无法由正常自动路径成功推断故障恢复通过。Konachan、GNOME、Mac、AppImage、完整详情与可见交互验收均未提升，任务保持部分完成。
