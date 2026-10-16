# 锁定依赖公开公告审视（2026-10-16，M5-05）

初批发现三包命中；下方保留当时证据。自然恢复接续已最小更新rustls0.23.46并为GTK3的glib0.18.5回移上游修复，详见[补丁批次](#安全补丁与gtk3兼容回移2026-10-16)。维护提示及完整安全交付仍未闭环，当前任务在[TODO第2节](../../TODO.md#2-下一轮起点)。

## 方法与证据

以当前锁、Cargo metadata及许可清单的SHA绑定425条公开注册表记录（339 Cargo、86 npm），查询官方OSV版本接口；只发送公开包名和版本，不发送源码、路径或凭据。包含当前Linux全特性／构建／测试依赖及npm锁内可选包，不代表其他平台解析结果。time 0.1.44及lodash 4.17.11阳性对照均有命中，不计入425条。

[OSV接口契约](https://google.github.io/osv.dev/post-v1-querybatch/)按请求顺序对应结果，批量只给ID和修改时间；脚本验证数量／结构，处理分页，每批100条、最多3页、响应4MiB／20秒，无重定向，错误或截断不会记作无命中。实际5个批量响应完整，3包命中、422条无命中；后续补读7份公告详情。无命中仅代表此时数据库版本匹配结果，不证明安全或路径不可达。

[机器摘要](dependency-advisories-2026-10-16.json)保留锁／清单／采样器摘要及详情。原始queries、5份响应、冻结采样器、summary、details与完整公告JSON保留`.tools/runtime/dependency-advisories-2026-10-16`。批量冻结采样器与后补详情代码范围不同，原始证据不覆盖重写。两项离线风险测试覆盖清单／锁绑定、非公开记录排除及响应拒绝；不等于依赖漏洞修复测试。

## 风险与当前边界

| 锁定包 | 公告／性质 | 当前判断与下一步 |
| --- | --- | --- |
| rustls 0.23.45 | RUSTSEC-2026-0346至0349，官方修复均为≥0.23.46 | 优先核对官方发布及reqwest兼容，最小更新锁并完整回归；本批未改依赖 |
| glib 0.18.5 | GHSA-wrw7-89jp-8q8g与RUSTSEC-2024-0429为同一VariantStrIter unsoundness | 官方修复≥0.20.0；先查GTK3／Tauri绑定与实际调用链，不能直接跨API升级或更换宿主GTK／WebKit |
| proc-macro-error 1.0.4 | RUSTSEC-2024-0370，unmaintained | 单列维护风险，查引入链及可兼容替代，不把维护提示等同已证实可利用漏洞 |

rustls当前features为ring／std／tls12，没有brotli。0346要求自定义ClientSessionStore调试输出会话值，普通连接及内置缓存Debug不受该路径影响；0348要求非默认brotli证书解压特性，本解析图不满足该条件。0347涉及启用ECH、握手前缓冲应用数据和ECH被拒绝组合；0349涉及未认证ServerHello更新后续密钥交换偏好。尚未完成整个reqwest与应用的可达性审计，不能由局部源码搜索推断其余公告全部不可达。公告证据：[0346](https://rustsec.org/advisories/RUSTSEC-2026-0346.html)、[0347](https://rustsec.org/advisories/RUSTSEC-2026-0347.html)、[0348](https://rustsec.org/advisories/RUSTSEC-2026-0348.html)、[0349](https://rustsec.org/advisories/RUSTSEC-2026-0349.html)。

glib公告涉及VariantStrIter迭代接口的未定义行为，修复版本与GTK3现有绑定有兼容约束。[官方公告](https://rustsec.org/advisories/RUSTSEC-2024-0429.html)。proc-macro-error为停止维护提示。[官方公告](https://rustsec.org/advisories/RUSTSEC-2024-0370.html)。本审视不覆盖系统GTK／WebKit／原生SQLite、未公开漏洞、生产可达性、发行平台或完整许可证义务。

## 接续验收

rustls最小补丁后运行完整离线回归、格式与严格Clippy、匿名TLS读取、普通Release及许可证／漏洞清单再生成，确认实际解析与发布产物。随后评估glib兼容修复及维护依赖。账号凭据、源站写入、宿主共享环境及其他平台均未因本批获得新验证。

## 安全补丁与GTK3兼容回移（2026-10-16）

按新授权自然恢复接续。官方[rustls0.23.46发布](https://github.com/rustls/rustls/releases/tag/v%2F0.23.46)已核对；reqwest0.12.28的本地发布清单要求rustls`0.23.4`，补丁满足该约束。项目专属缓存下载0.23.46，锁中仅该包版本／校验和变化；随后glib的来源变化单列。无宿主库、全局工具或账号凭据操作。

GTK3／WebKitGTK依赖glib0.18；直接跨到0.20不能修复现有类型依赖。上游0.18分支仍含原错误，因此使用[项目内副本](../../src-tauri/vendor/README.md)回移[官方两行修复](https://github.com/gtk-rs/gtk-rs-core/commit/b5a4071e439bef2b5eea76c3aa25e5ae84839e34)。原crates.io发布包SHA与历史锁一致，121个发布文件全部保留；`verify_vendor.py --archive`验证原包摘要／逐文件字节，唯一差异为可变out-pointer两行。MIT LICENSE／COPYRIGHT保留，未改版本或公开API，未修改Cargo缓存或宿主GTK／WebKit。

新增来源／改动验证器拒绝补丁任一行回退、额外／其他代码变化、许可符号链接、来源与包身份替换；4组回归通过。许可清单／原文工具仅接受这一个经验证的path补丁；公开公告查询仍发送glib0.18.5并附本地修复证明，未经验证的本地包先报错。补丁版425条OSV版本查询与双生态阳性对照完整：423无命中，glib两ID仍命中、proc-macro-error维护提示仍命中。没有因path来源漏掉glib或把本地修复当上游修复版本。原始证据在`.tools/runtime/dependency-advisories-vendor-2026-10-16`；rustls单独补丁批次在`dependency-advisories-rustls-patch-2026-10-16`。

优化风险回归：同一源码／编译器`-O`，保留的原注册表与补丁Release rlib具有相同Cargo profile／feature集合／rustc ID；原版程序退出-11（SIGSEGV），补丁程序全部入口通过，未生成core文件。此对照使用已留存rlib，不冒称重新构建原版。源码、两份rlib／程序摘要、stdout及退出码在`.tools/runtime/glib-optimized-control-2026-10-16`。应用另新增Linux Release集成测试，覆盖next／next_back／nth／nth_back／last、混合方向、空值／空集合与错误类型，两项通过，并纳入CI。

完整普通Rust514／smoke543通过，各8 ignored；格式和严格全目标／全特性Clippy通过。path副本使原glib的34条既有括号／生命周期风格警告可见，未为维持两行补丁而重写上游或添加lint豁免。前端11组101项、类型0错误／警告、60＋7＋5统计工具和46项验证工具通过。许可425条／274份原文再生成并只读核对，仍有4条已安装缺原文及35条仅锁证据；未宣称发行许可齐全。

rustls单独补丁的普通Release构建通过；使用升级后的匿名客户端读取已知Safe ID1270237／1262252，元数据／CDN均HTTP200，正文366779／347805B及完整解码／尺寸／SHA通过。该证据只覆盖匿名读取，不证明登录、全部网络路径或其他平台；原始回执在`.tools/runtime/rustls-tls-2026-10-16`。

接入glib后的KDE五阶段取消／保存／重启恢复／撤销／撤销后重启全部通过，实际WebView可见，合成GTK目录响应，真实Safe Sample445829B、SHA／数据库完整性及授权撤销核对通过；不等于实体选择或Portal验收。最后普通Release重新构建22.01秒，smoke和测量协议标记缺席，生产下载打开／Sample查看／恢复副本标记保留。原始GUI批次在`.tools/runtime/security-vendor-directory-2026-10-16`，[补丁机器摘要](dependency-remediation-2026-10-16.json)绑定当前公告查询、原版／补丁对照、TLS、KDE与普通产物证据。

剩余proc-macro-error由glib-macros0.18.5及gtk3-macros0.18.2引入，为编译期停止维护提示，当前未替换宏框架，不等同已有可利用漏洞，也不把此项静默忽略。后续跟踪GTK3兼容维护方案；系统库、其他平台、未公开问题及整个安全交付仍在M5-05范围。
