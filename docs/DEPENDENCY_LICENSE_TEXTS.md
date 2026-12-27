# 依赖许可与声明原文归档

依据2026-12-27的[声明清单](DEPENDENCY_LICENSES.md)与输入锁；[机器索引](dependency-license-texts.json)绑定原清单、包清单与原文字节摘要。

共218条依赖记录；190条找到本地许可原文，1条由匹配包提交或源码明确引用的官方原文补充，0条有读取问题，0条仅有声明，2条已安装但缺原文，25条未安装。

[原文合集](THIRD_PARTY_LICENSE_TEXTS.txt)按SHA-256去重保留164份原始文本，共581773字节。机器索引按包记录文件名／来源，offset与bytes指向合集内未经换行转换的原文字节。

覆盖Linux x86_64与Windows x86_64 Cargo解析闭包并集及npm锁；上游原文绑定安装包清单、Cargo VCS或npm发布元数据与锁内完整性，以及归档／原Git blob摘要。npm原生包可经精确可选依赖主包或已审阅的Sigstore来源／发布证明回执绑定提交；离线归档只检查证据绑定，不重新验签／刷新TUF，不证明二进制可复现。源码明确引用的MPL官方正文另标source-referenced-official-license，保留固定提交、安装源码与引用原件摘要，不冒充仓库内独立许可文件。未推断声明的全部条款覆盖或选择双重许可；系统库／其他非目标平台、未安装包原文与发行审视仍须完成。应用自身已于2026-10-20决定[暂不公开授权、保留版权](APPLICATION_LICENSE.md)，不改变本归档的第三方许可范围。

## 已安装但缺独立原文

| 包 | 版本 | 原声明 |
| --- | --- | --- |
| is-reference | 3.0.3 | MIT |
| locate-character | 3.0.0 | MIT |

## 匹配包提交的上游补充

来源保留在[补充清单](dependency-license-supplements.json)。Cargo核对包清单与VCS；npm核对锁内integrity／tarball、发布元数据gitHead，原生包可经已安装主包的精确optionalDependencies或已审阅的Sigstore来源／发布证明回执绑定。回执与原证明逐字节绑定，并核对包／锁摘要／提交／身份／验证器；这项离线检查不重新验签或刷新TUF。每份原Git blob／归档摘要另验；此链不证明原生二进制可复现，不代替发行审视。

| 包 | 版本 | 对应提交原文 |
| --- | --- | --- |
| @rolldown/binding-linux-x64-gnu | 1.2.13 | [LICENSE](https://github.com/rolldown/rolldown/blob/f7de35f45bcd4cb8e4b6d8d11e74fbfb20b03127/LICENSE)、[THIRD-PARTY-LICENSE](https://github.com/rolldown/rolldown/blob/f7de35f45bcd4cb8e4b6d8d11e74fbfb20b03127/THIRD-PARTY-LICENSE) |

源码明确引用的官方正文以source-referenced-official-license独立标记；记录中的reference绑定固定提交源文件、安装源码、归档源文件与其明确许可URL，正文绑定Mozilla官方纯文本URL及摘要。此方式只适用于已审阅的MPL2.0引用，不自动跟随任意URL，不替代源码提供与完整发行义务核验。

## 缺项调查证据

固定版本的补充调查见[验证索引](validation/README.md)，当前缺项以上表及机器索引为准。不把同名通用SPDX文本或未绑定提交的主包许可冒充该包原文。

## 可复现核对

输入锁或包清单变化时，先重新生成声明清单，再使用同一批Cargo元数据更新本归档。只读核对：

```bash
python3 scripts/collect_license_texts.py --cargo-metadata .tools/runtime/license-metadata-linux.json --cargo-metadata .tools/runtime/license-metadata-windows.json --check
```

工具只读取对应已安装包内的许可／声明候选与显式license-file及显式归档证据；不执行依赖代码，不跟随许可链接，不安装缺失平台包。每文件1MiB、唯一原文32MiB、读取64MiB、遍历20万文件上限；超限或输入不一致不发布完整归档。缺项、仅锁证据与系统库／其他非目标平台增量均保留，未将某个SPDX声明当作已取得原文。
