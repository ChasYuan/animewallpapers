# 下载写盘核心与 Sample 正文阻碍（2026-10-12）

范围：M3-02／M3-03独立写盘基础、M2-03高清Sample契约探测。沿用Linux x86_64、项目Rust1.99.0、Node26.11.1／npm12.2.0及现有依赖／锁文件；无新依赖或系统配置修改。当前KDE桌面通过只读脚本仍返回locked，不运行可见交互验收。

## 源站探测与取舍

两条匿名API按ID读取Safe图片1270237／1262252，JSON身份、分级与字段解析成功。Sample分别声明1500×844／366779字节、1200×1429／347805字节，URL位于 `https://files.yande.re/sample/`。首轮未独立保存HTTP状态码，不能补写为200。

Python一次正文请求在TLS握手超时。独立curl两条GET使用HTTPS、禁重定向、8秒连接／20秒总时限及8MiB上限，均退出28、HTTP状态000，没有JPEG正文、尺寸、格式或解码证据。见[脱敏JSON](sample-body-source-2026-10-12.json)。这不能证明永久不可用；本轮也没有新增Rust高清读取进行交叉核验。已有assets.yande.re预览成功不能替代files.yande.re正文验收。

[Moebooru公开元数据模型](https://raw.githubusercontent.com/moebooru/moebooru/master/app/models/post/api_methods.rb)仅用于核对sample_url／尺寸／字节数字段线索，不代表目标站点正文可访问；yande.re官方API帮助在网页工具中仍404。未猜测替代CDN地址或修改代理／TLS设置，未请求原文件、登录或写源站。

因此不开放Sample按钮或扩大资源白名单，转向不依赖当前CDN／可见桌面的下载写盘核心；首版下载与高清需求不缩减。

## 写盘实现

[downloads.rs](../../src-tauri/src/downloads.rs)提供 `FileSpec`、`FileTransaction` 和完整 `FileReceipt`。它是Rust内部写盘层，尚无源站传输、IPC、UI、目录选择或数据库任务接入。

- `FileSpec`只能由Rust构造，不接受IPC反序列化；站点、稳定图片ID、JPEG／原文件变体和JPEG／PNG格式生成固定名称，不使用远端文件名或URL。元数据在创建文件前校验；最大256MiB是候选传输预算，尚未实测冻结。
- 目录由后续Rust平台层授权，当前层要求已有目录，拒绝目录本身为符号链接，不创建任意父目录。选定目录内以create_new创建唯一 `.download-*.part`，Unix权限0600；不存在覆盖已有临时文件的路径。
- 最多2个真实写盘线程，每任务4个排队分块，每块最多64KiB。生产者发送受背压，等待发送和当前写入各还可持有1块；不把队列256KiB称为全部进程内存上限。文件操作、哈希与同步均在专属线程，许可随实际线程结束归还。
- `write()`成功仅表示分块入队。流式写入检查累计字节数、有界签名／尾标记，生成SHA-256；可选可信预期SHA-256在完成前核对。提交要求恰好达到声明长度，JPEG的SOI／EOI或PNG签名／IEND一致。此层不执行完整图像解码、PNG全块CRC或JPEG结构验证，不宣称能检出所有图像损坏；缺少远端摘要时，本地新摘要只能用于后续一致性核验。
- 完整性通过后同步正文，使用同目录硬链接提交完整目标，再清理本任务临时文件并同步目录，最后返回路径／字节数／摘要回执。存在目标（含符号链接、以及初始化后其他任务创建的目标）拒绝覆盖；重名UI与重复文件策略尚待接入。不支持硬链接的文件系统返回失败，不降级为可能覆盖的rename。
- `cancel()`标记取消、关闭生产者并等待写盘收尾；丢弃任务也会关闭通道并触发清理。取消在分块及提交前检查；已开始不可逆提交时，丢弃future不能被解释为“最终文件一定不存在”，后续任务层必须核验。取消／失败只处理本任务临时路径，不扫描或批量删除其他文件。
- 已提交后目录同步失败返回 `download_commit_unknown`，保留完整目标，要求核验再决定重试；不能宣称未提交。成功提交但临时清理失败则回执标记 `temporaryCleanupFailed`；未提交且清理失败返回 `download_cleanup`。没有用删除完整目标伪装事务回滚。

当前没有持久任务记录、可恢复进度、断点续传、启动扫描或打开文件入口；进程崩溃可能留下临时文件或未收到回执的完整文件，这些必须在M3-03后续实现与断电／重启测试中处理。目录授权及文件系统并发替换防护也须在平台接入时按能力范围继续核验；本轮只证明既定测试目录和静态符号链接拒绝场景。

## 验证

新增 [12项测试](../../src-tauri/src/downloads/tests.rs)：

1. 完整文件、受控名称、回执字节数／SHA-256、无残留临时文件与Unix权限。
2. 短读、错误SHA-256、错误格式边界均不提交。
3. 超大分块／累计超额取消并清理。
4. 显式取消与丢弃任务清理，完整流未收到commit也不生成最终文件。
5. 2线程限额、真实收尾后额度恢复。
6. 超过队列容量的连续分块保持顺序与完整正文。
7. 既存目标及提交时重名竞态保留原文件。
8. 无效身份／大小／摘要／变体及不存在／非目录路径不创建临时文件。
9. 符号链接目录与目标拒绝，不写外部文件。
10. PNG尾标记跨分块与Konachan命名（仅模拟，不是Konachan源站下载）。
11. 用真实只读文件描述符触发写入错误，提交停止、旧目标保留。
12. 只读 `/dev/null` 的fsync失败模拟目录持久性未确认，返回未知结果并保留已提交完整文件，不修改设备或宿主配置。

上述输入是自行构造的格式边界模拟字节，不是经过解码验证的站点图片。测试仅使用专属 `/tmp/animewallpaper-download-*`，RAII清理本次资源；实际ENOSPC、真实权限拒绝、临时清理失败、掉电和跨平台文件系统语义尚未实测。

实际命令：

```bash
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml downloads::
npm run rust -- test --locked --offline --manifest-path src-tauri/Cargo.toml
npm run rust -- fmt --check --manifest-path src-tauri/Cargo.toml
npm run rust -- clippy --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- -D warnings
npm run test:validation
npm run test:performance
npm run check
npm run tauri -- build --no-bundle -- --locked --offline
```

216项Rust通过（177单元、9账号模拟、30查询契约）；6项验证工具、6项性能统计通过；Svelte零错误／警告、Rust格式／全目标全特性严格Clippy、Vite与普通Linux原生Release构建通过。首轮新测试曾因临时Vec跨await借用报E0716，改为稳定绑定后全部复验通过；没有类型逃逸。原生产物仍不是AppImage，未推送或执行远端CI。

本轮没有对用户下载目录、业务数据库、缓存、收藏或账号做写入；没有新GUI或生产IPC入口。测试日志保留 `.tools/runtime/download-writer-test-2026-10-12.log`，Sample原始探测临时文件在提取脱敏证据后清理；已有专用工具链、缓存、运行数据与用户修改继续保留。

M3-02／M3-03保持未勾选。后续优先接入版本化任务持久化与未知提交核验／恢复、受控传输与共享调度，再按真实文件契约及平台目录授权开放UI；同时在可见桌面补既有查看页／补全验收。Konachan、AppImage、GNOME、Mac与完整下载／壁纸闭环没有提升为通过。
