# 依赖许可与声明原文归档

依据2026-10-16的[声明清单](DEPENDENCY_LICENSES.md)与输入锁；[机器索引](dependency-license-texts.json)绑定原清单、包清单与原文字节摘要。

共425条依赖记录；380条找到本地许可原文，6条由匹配包提交的上游补充，0条有读取问题，0条仅有声明，4条已安装但缺原文，35条未安装。

[原文合集](THIRD_PARTY_LICENSE_TEXTS.txt)按SHA-256去重保留274份原始文本，共1014511字节。机器索引按包记录文件名／来源，offset与bytes指向合集内未经换行转换的原文字节。

仅当前Linux Cargo解析闭包与npm锁；上游原文绑定安装包清单、Cargo VCS或npm发布元数据与锁内完整性，以及归档／原Git blob摘要。npm原生包可经精确可选依赖主包绑定发布提交，不证明二进制可复现。未推断声明的全部条款覆盖或选择双重许可；系统库／其他目标、未安装包原文、应用许可与发行审视仍须完成。

## 已安装但缺独立原文

| 包 | 版本 | 原声明 |
| --- | --- | --- |
| selectors | 0.38.0 | MPL-2.0 |
| @rolldown/binding-linux-x64-gnu | 1.2.13 | MIT |
| is-reference | 3.0.3 | MIT |
| locate-character | 3.0.0 | MIT |

## 匹配包提交的上游补充

来源保留在[补充清单](dependency-license-supplements.json)。Cargo核对包清单与VCS；npm核对锁内integrity／tarball、发布元数据gitHead，原生包可经已安装主包的精确optionalDependencies绑定。每份原Git blob／归档摘要另验；此链不证明原生二进制可复现，不代替发行审视。

| 包 | 版本 | 对应提交原文 |
| --- | --- | --- |
| alloc-stdlib | 0.3.0 | [LICENSE](https://github.com/dropbox/rust-alloc-no-stdlib/blob/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/LICENSE) |
| defmt-parser | 1.0.0 | [LICENSE-MIT](https://github.com/knurling-rs/defmt/blob/4a8cdb44891ed57b8ff5a023b6bec7137c48708f/LICENSE-MIT)、[LICENSE-APACHE](https://github.com/knurling-rs/defmt/blob/4a8cdb44891ed57b8ff5a023b6bec7137c48708f/LICENSE-APACHE) |
| dlopen2 | 0.8.2 | [LICENSE](https://github.com/OpenByteDev/dlopen2/blob/cc80e4a0a90d499b677fdf7743699b4b3a43a989/LICENSE) |
| dlopen2_derive | 0.4.3 | [LICENSE](https://github.com/OpenByteDev/dlopen2/blob/cc80e4a0a90d499b677fdf7743699b4b3a43a989/LICENSE) |
| libappindicator-sys | 0.9.0 | [LICENSE-MIT](https://github.com/tauri-apps/libappindicator-rs/blob/eafd1e3682a1247f595410266091e9684021cb6f/LICENSE-MIT)、[LICENSE-APACHE](https://github.com/tauri-apps/libappindicator-rs/blob/eafd1e3682a1247f595410266091e9684021cb6f/LICENSE-APACHE) |
| @tauri-apps/cli-linux-x64-gnu | 2.12.1 | [LICENSE-MIT](https://github.com/tauri-apps/tauri/blob/30da1fd6e17de6107ecc850c95dfb16b5729f2dd/LICENSE-MIT)、[LICENSE-APACHE-2.0](https://github.com/tauri-apps/tauri/blob/30da1fd6e17de6107ecc850c95dfb16b5729f2dd/LICENSE-APACHE-2.0) |

## 缺项调查证据

固定版本的补充调查见[验证索引](validation/README.md)，当前缺项以上表及机器索引为准。不把同名通用SPDX文本或未绑定提交的主包许可冒充该包原文。

## 可复现核对

输入锁或包清单变化时，先重新生成声明清单，再使用同一份Cargo元数据更新本归档。只读核对：

```bash
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata-security-vendor-2026-10-16.json --check
```

工具只读取对应已安装包内的许可／声明候选与显式license-file及显式归档证据；不执行依赖代码，不跟随许可链接，不安装缺失平台包。每文件1MiB、唯一原文32MiB、读取64MiB、遍历20万文件上限；超限或输入不一致不发布完整归档。缺项、仅锁证据与系统库／其他平台增量均保留，未将某个SPDX声明当作已取得原文。
