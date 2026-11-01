# Konachan 网页会话方案

## 当前唯一实现：120d586b验证方案

以用户已验证的120d586b为准：Tauri图库 → Rust查询与会话编排 → 隔离Electron原生网页角色 → 固定隔离世界DOM提取 → Rust解析／预览／缓存。搜索、翻页、详情标签、取消后立即重试、停留后继续，以及验证窗口显示／收起均获用户确认。程序与源码快照保留，清理不覆盖检查点。完整身份及边界见[验收记录](validation/konachan-app-window-2026-11-01.json)。

当前保留此双运行时方案，不把Tauri主界面迁移到Electron；统一外壳留待未来评估。Electron只承担Konachan网页角色，yande.re和共用Rust业务继续沿用现有链路。正式运行时交付解决的是该网页角色的依赖分发，不另建图库／下载／数据库业务。

- 原生宿主正常加载`https://konachan.com/post`及官网脚本；不用CDP、浏览器扩展、preload、UA修改、API探测、Cookie迁移或响应转下载。
- `BrowserWindow`初始`show:false`、`backgroundThrottling:false`。需要人工验证时显示同一窗口；读取就绪后收起。不移植旧WebKit透明映射技巧，不自动操作验证码。
- 使用随机内存分区、自有临时XDG与用户配置目录。Cookie不导出给Rust或UI。主页面无Node、Tauri或业务IPC权限；拒绝额外窗口、下载与权限申请，主框架导航受官网／挑战地址约束。
- Rust从结构化SearchSpec生成地址，校验有限DOM与Post。图片沿用Rust匿名请求、许可、缓存及解码约束。列表最多两个字面包含／排除标签；工作源码新增宽高／比例／分数／日期／投稿者及排序／时段评分排行，另行验证，不属于120d586b既有验收。账号、补全、随机、高清与写回未开放。
- 只使用已配置的Electron宿主。未配置或无法启动时返回`native_host_missing`，不回退WebKit、不调用系统浏览器，也不静默尝试其他读取路线。

## 生命周期与连接恢复

同一会话串行读取。普通取消保留上下文，代次校验丢弃迟到结果；网络失败、等待超时或连续挑战暂停读取。下一次用户搜索／手动重试继续原会话，不自动保活、重载或重建。

同一次请求识别三个不同主文档为挑战后暂停；同DOM、子框架、同文档导航不累计。网页等待300秒，Rust端留10秒回执余量；取消确认3秒。命令8192字节、回复头512字节、DOM正文2MiB、会话4096次请求上限保持。DOM提取累计最多500000字符、100条图片和256段注册脚本；这些是提取／传输限制，不是主页面所有网络资源的硬上限。

协议损坏、角色退出、设置中的“结束会话”、关闭可见验证窗口或退出应用会回收角色。关闭窗口仍表示结束会话；没有改成隐藏。内存会话退出后可能需要重新人工验证，不能承诺网站永久通行或不再挑战。异常强制终止可能遗留临时文件，清图片缓存不等于结束网页会话。

## 启动与验证

当前仍为本机Linux普通Release，程序版本号1.0.3，开发目标1.0.4；依赖本机已验证的Electron43，尚非正式AppImage。当前试用入口、数据位置及回退入口见[使用指南](TRIAL.md#konachan-工作区候选)。冻结程序与历史证据不因清理而改写为新源码验收。

当前宿主离线测试：`npm run test:konachan-host`。必要的真实原生本地呈现检查使用`python3 scripts/konachan_native_host_trial.py --local`；不请求源站、不操作验证码。真实站／普通图库仅在读取契约或交互变化需要时复验，不重复已成功实验。完整检查按[开发指南](DEVELOPMENT.md#按改动运行检查)执行。

0591f45d的正常退出、数据恢复与短时持续使用已有[证据](validation/konachan-native-lifecycle-2026-11-01.json)；61db3d7f恢复逻辑与取消重试已有[证据](validation/konachan-recovery-2026-11-01.json)；dea579d6后台调度、收起及约5分钟完整应用采样已有[证据](validation/konachan-background-scheduling-2026-11-01.json)。各记录保留自己的程序身份和观察范围；现有采样已按用户决定接受，实际发行环境按[TODO](../TODO.md#当前待办)核验。

## 后续验证与停止条件

用户已接受现有5分钟完整应用资源采样作为本轮稳定性基线，不再把追加长期采样或等待自然故障作为1.0.4上线前置。功能与交付的顺序和完成条件只在[当前待办](../TODO.md#当前待办)维护，自然使用反馈与恢复问题随出现定向处理。

保留成功程序和源码，一次只改变一个关键变量；重复受限且没有新增证据时停止自动请求，保留数据与明确恢复入口。新平台分别验证原生窗口和真实会话，不将Linux结果推广到Wayland／X11之外的其他运行时。

不重复WebKit／CDP失败实验。旧实现及诊断入口已从工作源码移除，历史程序、证据和方案记录保留供追溯，不作为可选择后端。清理范围见[审查记录](KONACHAN_CLEANUP_REVIEW.md)。

## 历史依据

清理前的设计比较、官方引用、各轮方案与停止条件见[历史方案](history/2026-11-01/KONACHAN_SESSION_PLAN.before-cleanup.md)。其中旧命令仅供历史追溯，不再提供执行入口；当时的通过／失败结论不回写。

官方接口依据保留：[Electron43 BrowserWindow](https://raw.githubusercontent.com/electron/electron/v43.0.0/docs/api/browser-window.md)、[WebPreferences](https://raw.githubusercontent.com/electron/electron/v43.0.0/docs/api/structures/web-preferences.md)、[Konachan搜索说明](https://konachan.com/help/posts)。官方说明不能代替当前目标站与实际包验收。
