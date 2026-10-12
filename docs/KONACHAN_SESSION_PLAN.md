# Konachan 交互验证与会话候选方案

日期：2026-10-12。关联M0-03／M0-06／M2-10／M4-01。本文件是调研与实验计划，不是已实现的认证方案，也不改变既有受限能力状态。

## 已知事实与证据

- 用户报告：正常浏览器中手动完成Cloudflare验证后可以访问Konachan。尚未由本应用复验，不把所有403都认定为同一原因。
- Cloudflare说明验证后可签发 `cf_clearance`，通行状态绑定访客／设备；有效期由站点设定，也可能提前失效。默认30分钟不是Konachan实测值。见[Clearance](https://developers.cloudflare.com/cloudflare-challenges/concepts/clearance/)与[Challenge Passage](https://developers.cloudflare.com/cloudflare-challenges/challenge-types/challenge-pages/challenge-passage/)。
- 嵌入式浏览器支持有限，普通HTTP工具不能完成需要浏览器执行的挑战；人工验证可行与HTTP请求复用可行是两个问题。见[支持环境](https://developers.cloudflare.com/cloudflare-challenges/reference/supported-browsers/)与[挑战限制](https://developers.cloudflare.com/cloudflare-challenges/concepts/how-challenges-work/)。
- 本项目锁定Tauri2.12.2源码提供Rust侧 `cookies_for_url` 和 `data_directory`，只能证明有接口，不能证明本机WebKitGTK能通过挑战、会话可靠持久化，或迁入reqwest后有效。

## 建议实验顺序

1. 建立用户主动打开、可见、按站隔离的验证窗口；主应用能力仅授予本地主窗口，远端窗口无业务IPC／文件／数据库权限。正常导航和站点自身脚本留在隔离窗口，数据适配器继续只解析经过校验的数据，不执行抓取到的脚本。
2. 用户手动完成验证后，确认返回正常源站内容；由Rust针对固定Konachan HTTPS源站读取必要会话，不将Cookie值经UI、日志或导出传递。先尝试内存会话，不改变浏览器UA／指纹或网络配置来规避挑战。
3. 使用同网络条件进行有界、只读API／网页请求，独立验证是否仍被挑战、JSON／HTML结构是否正确。浏览器成功但Rust失败时保持受限，不重复搬运Cookie或循环请求；需另评估受支持的接入方式，不引入常驻自动化浏览器。
4. 分别验证通行失效、网络变化、重启、清除会话和主动重新验证。再次受限时显示“需要重新验证”，保留本地数据。只存会话状态元数据，Cookie仅在已验证的系统安全存储可用时选择持久化；不可用则仅内存。
5. 通行验证与源站登录分开。登录必须确认稳定账号ID；仅向已核对源站发送其凭据，不送往CDN／另一站／重定向目标。按站、账号隔离，退出／切换账号暂停旧队列。

用户日常浏览器的Cookie不自动读取，也不要求手工发到聊天。系统浏览器打开网站本身不会把其Cookie共享给Tauri或Rust；如果嵌入式窗口无法通过验证，先提供打开官网及明确受限提示，保留接入阻碍。

## 尚未通过的验收

本机人工验证、正常页面读取、Rust复用、账号身份、重启存储、失效恢复均未测试。本轮仅匿名下载公开favicon／上游许可证，没有登录、读取私人Cookie、自动解决挑战或源站写入。实际写回仍须针对测试账号与操作授权，按M4恢复原状态。
