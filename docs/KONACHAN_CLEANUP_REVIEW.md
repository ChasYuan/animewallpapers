# Konachan 实现清理与关联审查（2026-11-01）

以用户确认的120d586b方案为唯一工作源码实现。清理前完整源码保存在`.tools/snapshots/2026-11-01-before-konachan-cleanup`；120d586b及此前成功程序、源码快照、历史证据和试用数据保留。未运行目录清扫、Git重置、数据迁移或历史证据覆盖。

## 清理范围

| 内容 | 处理与依据 |
| --- | --- |
| `site_access/native_provider.rs` | 删除旧GTK／WebKit网页宿主、透明映射、Cookie诊断等实现；当前Electron路线不调用它 |
| `site_access/visibility_tests.rs` | 删除仅覆盖旧WebKit映射技巧的原生测试，历史结果保留 |
| `site_access/webpage_tests.rs` | 两项仍适用的HTML契约迁至`providers/konachan/webpage_tests.rs`；删除两项旧WebKit会话／存储专属测试 |
| `--konachan-webpage`及导出函数 | 删除旧原生角色启动入口及库导出 |
| Rust会话双后端分支 | 删除WebKit自进程启动、Bootstrap、旧请求格式、后端布尔标记与旧成功状态；统一现行Electron URL帧、310秒等待及可恢复错误保留语义 |
| 旧取消通道子端读取 | 删除仅WebKit使用的open/load接口；保留现行共享8字节取消文件及单调代次，测试直接检查文件字节 |
| 独立Chromium／调试管道脚本及测试 | 删除`konachan_browser_trial.py`、`konachan_browser_trial_test.py`、`konachan-browser-reader.mjs`、`konachan-browser-reader.test.mjs`；环境隔离与进程清理函数迁入现行原生探测器，并保留对应测试 |
| 专属依赖 | 移除直接javascriptcore依赖及WebKit v2_40特性；WebKit恢复为smoke-test可选直接依赖。Tauri主界面及原有诊断仍需要其传递依赖，不删除底层包／许可记录。libc仍用于现行取消与进程管理 |
| API残留 | 删除Konachan API数组适配；按ID API地址生成明确拒绝Konachan。保留网页注册数据的共用JSON解码器，不把它误判为API请求实现 |
| 当前说明 | 更新README／架构／隐私／源站契约及仓库规则；旧会话方案归入history，不再列为可运行路线 |

## 保留并复核的关联改动

- 图库SearchSpec、标签按钮与手动输入的一致查询、搜索／浏览历史、按ID网页重开：是已验成功流程的一部分。
- Konachan匿名预览URL／JPEG校验、Rust资源许可与缓存：仍负责图库显示，未删除共用解析、图片和缓存链路。
- 下载／高清能力限制、账号能力隔离与前后端能力夹具：防止匿名预览开放后误开其他能力，继续保留。
- yande.re API优先与有限HTML回退、原有账号／下载／数据库／平台诊断：不属于旧Konachan方案，继续保留。无新增数据库迁移，无依赖版本升级。
- 对照全部已修改生产模块、前端调用方及测试用途，未发现应直接丢弃的其他用户改动；不做格式化或结构拆分等无关清理。

## 审查中修正的问题

此前接入修改将`lookup::read_path`中yande.re API响应交给`parse_webpage`，会破坏历史／收藏按ID重开。恢复为按ConnectionPath分别调用API、HTML与离线解析器，新增使用实际API／HTML／离线夹具的分派测试，并检查交叉响应拒绝。Konachan仍提前进入独立的同会话网页读取分支。

## 保护成功路线

`electron_host.cjs` SHA-256仍为`3ebe48c5c8df0dd9afc9bbc57acea3bba2e80cfbde6cc1dfe9d8b7e65ae072e4`，`webpage_snapshot.js`仍为`552406a7a203c3c49ae27af7e317f8f2eb76d3cfda69efe4b762c7be8441f754`，与120d586b验收记录一致。正常配置的宿主参数、私有XDG、窗口／节流／内存会话与DOM读取行为保持。缺少／错误宿主路径明确返回`native_host_missing`，不再启动失败的旧路线；新增路径校验回归。

当前普通试用仍使用已验120d586b冻结程序；清理源码的新构建不回写为原程序或原GUI结果。历史启动器只指向各自冻结的成功程序，供回退，不是工作源码的后端选项。

## 验证

前端／工具17组、Rust默认761项与全特性801项（各14忽略）、严格Clippy、fmt、普通Release构建通过。新程序内嵌宿主／提取脚本字节核对一致，旧入口／协议标记不存在；四个成功程序摘要未变。清理版独立保存在`.tools/ordinary/konachan-cleanup-2026-11-01`，未启动或替换日常窗口。完整结果与程序身份见[清理验证记录](validation/konachan-cleanup-2026-11-01.json)。不重复未受影响的源站验证，不自动操作验证码，不把离线通过当作长期稳定性证据。
