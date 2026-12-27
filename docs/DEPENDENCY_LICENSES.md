# 依赖许可证声明清单

证据日期：2026-12-27。原始结构化记录见 [dependency-licenses.json](dependency-licenses.json)。

Rust范围为Linux x86_64与Windows x86_64、全部特性的已解析依赖并集（含构建／测试依赖）；npm列出锁文件全部条目，区分已安装包清单与仅锁文件声明。按原文记录，未替项目选择双重许可，不表示所有依赖都会进入运行产物。

不包含系统GTK／NSS／图形驱动／Secret Service与Windows系统运行库、其他非目标平台Rust增量、完整许可全文与声明、发行许可选择或法律审视。应用Cargo清单当前未声明许可证；图标ISC只覆盖图标。完整发行审视仍待完成。

复现：先按 [开发指南](DEVELOPMENT.md#许可材料与依赖核对) 生成离线元数据，再执行 `python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/license-metadata-linux.json --cargo-metadata .tools/runtime/license-metadata-windows.json`；输入锁摘要和包清单摘要保留。

## Rust（145条）

| 包 | 版本 | 原声明 | 证据 |
| --- | --- | --- | --- |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | 本地包清单 |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT | 本地包清单 |
| autocfg | 1.5.1 | Apache-2.0 OR MIT | 本地包清单 |
| base64 | 0.22.1 | MIT OR Apache-2.0 | 本地包清单 |
| base64 | 0.23.1 | MIT OR Apache-2.0 | 本地包清单 |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | 本地包清单 |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | 本地包清单 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | 本地包清单 |
| byteorder-lite | 0.1.0 | Unlicense OR MIT | 本地包清单 |
| bytes | 1.12.1 | MIT | 本地包清单 |
| cc | 1.7.0 | MIT OR Apache-2.0 | 本地包清单 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | 本地包清单 |
| cfg_aliases | 0.2.2 | MIT | 本地包清单 |
| chacha20 | 0.10.2 | MIT OR Apache-2.0 | 本地包清单 |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | 本地包清单 |
| cpufeatures | 0.3.1 | MIT OR Apache-2.0 | 本地包清单 |
| crc32fast | 1.5.2 | MIT OR Apache-2.0 | 本地包清单 |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | 本地包清单 |
| digest | 0.10.7 | MIT OR Apache-2.0 | 本地包清单 |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 | 本地包清单 |
| fallible-iterator | 0.3.0 | MIT/Apache-2.0 | 本地包清单 |
| fallible-streaming-iterator | 0.1.9 | MIT/Apache-2.0 | 本地包清单 |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | 本地包清单 |
| find-msvc-tools | 0.1.14 | MIT OR Apache-2.0 | 本地包清单 |
| flate2 | 1.1.10 | MIT OR Apache-2.0 | 本地包清单 |
| form_urlencoded | 1.2.2 | MIT OR Apache-2.0 | 本地包清单 |
| futures-channel | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-core | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-io | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-sink | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-task | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-util | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| generic-array | 0.14.7 | MIT | 本地包清单 |
| getrandom | 0.2.17 | MIT OR Apache-2.0 | 本地包清单 |
| getrandom | 0.4.3 | MIT OR Apache-2.0 | 本地包清单 |
| http | 1.5.0 | MIT OR Apache-2.0 | 本地包清单 |
| http-body | 1.1.0 | MIT | 本地包清单 |
| http-body-util | 0.1.5 | MIT | 本地包清单 |
| httparse | 1.10.1 | MIT OR Apache-2.0 | 本地包清单 |
| hyper | 1.12.0 | MIT | 本地包清单 |
| hyper-rustls | 0.27.10 | Apache-2.0 OR ISC OR MIT | 本地包清单 |
| hyper-util | 0.1.21 | MIT | 本地包清单 |
| icu_collections | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_locale_core | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_normalizer | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_normalizer_data | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_properties | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_properties_data | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_provider | 2.3.1 | Unicode-3.0 | 本地包清单 |
| idna | 1.1.0 | MIT OR Apache-2.0 | 本地包清单 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT | 本地包清单 |
| image | 0.25.10 | MIT OR Apache-2.0 | 本地包清单 |
| ipnet | 2.12.2 | MIT OR Apache-2.0 | 本地包清单 |
| itoa | 1.0.18 | MIT OR Apache-2.0 | 本地包清单 |
| libc | 0.2.190 | MIT OR Apache-2.0 | 本地包清单 |
| libsqlite3-sys | 0.38.2 | MIT | 本地包清单 |
| litemap | 0.8.3 | Unicode-3.0 | 本地包清单 |
| log | 0.4.34 | MIT OR Apache-2.0 | 本地包清单 |
| lru-slab | 0.1.3 | MIT OR Apache-2.0 OR Zlib | 本地包清单 |
| md-5 | 0.10.6 | MIT OR Apache-2.0 | 本地包清单 |
| memchr | 2.8.3 | Unlicense OR MIT | 本地包清单 |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | 本地包清单 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | 本地包清单 |
| mio | 1.2.4 | MIT | 本地包清单 |
| moxcms | 0.8.1 | BSD-3-Clause OR Apache-2.0 | 本地包清单 |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | 本地包清单 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | 本地包清单 |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | 本地包清单 |
| pin-project-lite | 0.2.17 | Apache-2.0 OR MIT | 本地包清单 |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| png | 0.18.1 | MIT OR Apache-2.0 | 本地包清单 |
| potential_utf | 0.1.6 | Unicode-3.0 | 本地包清单 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | 本地包清单 |
| pxfm | 0.1.30 | BSD-3-Clause OR Apache-2.0 | 本地包清单 |
| quinn | 0.11.12 | MIT OR Apache-2.0 | 本地包清单 |
| quinn-proto | 0.11.19 | MIT OR Apache-2.0 | 本地包清单 |
| quinn-udp | 0.5.16 | MIT OR Apache-2.0 | 本地包清单 |
| quote | 1.0.47 | MIT OR Apache-2.0 | 本地包清单 |
| rand | 0.10.3 | MIT OR Apache-2.0 | 本地包清单 |
| rand_core | 0.10.1 | MIT OR Apache-2.0 | 本地包清单 |
| rand_pcg | 0.10.2 | MIT OR Apache-2.0 | 本地包清单 |
| reqwest | 0.12.28 | MIT OR Apache-2.0 | 本地包清单 |
| ring | 0.17.14 | Apache-2.0 AND ISC | 本地包清单 |
| rusqlite | 0.40.2 | MIT | 本地包清单 |
| rustc-hash | 2.1.3 | Apache-2.0 OR MIT | 本地包清单 |
| rustls | 0.23.46 | Apache-2.0 OR ISC OR MIT | 本地包清单 |
| rustls-pki-types | 1.15.1 | MIT OR Apache-2.0 | 本地包清单 |
| rustls-webpki | 0.103.16 | ISC | 本地包清单 |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 | 本地包清单 |
| serde | 1.0.229 | MIT OR Apache-2.0 | 本地包清单 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | 本地包清单 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | 本地包清单 |
| serde_json | 1.0.151 | MIT OR Apache-2.0 | 本地包清单 |
| serde_urlencoded | 0.7.1 | MIT/Apache-2.0 | 本地包清单 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | 本地包清单 |
| shlex | 2.0.1 | MIT OR Apache-2.0 | 本地包清单 |
| simd-adler32 | 0.3.10 | MIT | 本地包清单 |
| slab | 0.4.12 | MIT | 本地包清单 |
| smallvec | 1.16.3 | MIT OR Apache-2.0 | 本地包清单 |
| socket2 | 0.6.5 | MIT OR Apache-2.0 | 本地包清单 |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | 本地包清单 |
| subtle | 2.6.1 | BSD-3-Clause | 本地包清单 |
| syn | 3.0.7 | MIT OR Apache-2.0 | 本地包清单 |
| sync_wrapper | 1.0.2 | Apache-2.0 | 本地包清单 |
| synstructure | 0.14.0 | MIT | 本地包清单 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | 本地包清单 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | 本地包清单 |
| tinystr | 0.8.4 | Unicode-3.0 | 本地包清单 |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT | 本地包清单 |
| tokio | 1.53.3 | MIT | 本地包清单 |
| tokio-macros | 2.7.2 | MIT | 本地包清单 |
| tokio-rustls | 0.26.6 | MIT OR Apache-2.0 | 本地包清单 |
| tokio-util | 0.7.20 | MIT | 本地包清单 |
| tower | 0.5.3 | MIT | 本地包清单 |
| tower-http | 0.6.11 | MIT | 本地包清单 |
| tower-layer | 0.3.3 | MIT | 本地包清单 |
| tower-service | 0.3.3 | MIT | 本地包清单 |
| tracing | 0.1.44 | MIT | 本地包清单 |
| tracing-core | 0.1.36 | MIT | 本地包清单 |
| try-lock | 0.2.5 | MIT | 本地包清单 |
| typenum | 1.20.1 | MIT OR Apache-2.0 | 本地包清单 |
| unicode-ident | 1.0.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | 本地包清单 |
| untrusted | 0.9.0 | ISC | 本地包清单 |
| url | 2.5.8 | MIT OR Apache-2.0 | 本地包清单 |
| utf8_iter | 1.0.4 | Apache-2.0 OR MIT | 本地包清单 |
| vcpkg | 0.2.15 | MIT/Apache-2.0 | 本地包清单 |
| version_check | 0.9.5 | MIT/Apache-2.0 | 本地包清单 |
| want | 0.3.2 | MIT | 本地包清单 |
| webpki-roots | 1.0.10 | CDLA-Permissive-2.0 | 本地包清单 |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | 本地包清单 |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | 本地包清单 |
| writeable | 0.6.4 | Unicode-3.0 | 本地包清单 |
| yoke | 0.8.3 | Unicode-3.0 | 本地包清单 |
| yoke-derive | 0.8.4 | Unicode-3.0 | 本地包清单 |
| zerofrom | 0.1.8 | Unicode-3.0 | 本地包清单 |
| zerofrom-derive | 0.1.8 | Unicode-3.0 | 本地包清单 |
| zeroize | 1.9.1 | Apache-2.0 OR MIT | 本地包清单 |
| zerotrie | 0.2.5 | Unicode-3.0 | 本地包清单 |
| zerovec | 0.11.8 | Unicode-3.0 | 本地包清单 |
| zerovec-derive | 0.11.6 | Unicode-3.0 | 本地包清单 |
| zlib-rs | 0.6.8 | Zlib | 本地包清单 |
| zmij | 1.0.23 | MIT | 本地包清单 |
| zune-core | 0.5.3 | MIT OR Apache-2.0 OR Zlib | 本地包清单 |
| zune-jpeg | 0.5.15 | MIT OR Apache-2.0 OR Zlib | 本地包清单 |

## npm（73条）

| 包 | 版本 | 原声明 | 证据 |
| --- | --- | --- | --- |
| @jridgewell/gen-mapping | 0.3.13 | MIT | installed-package-manifest |
| @jridgewell/remapping | 2.3.5 | MIT | installed-package-manifest |
| @jridgewell/resolve-uri | 3.1.2 | MIT | installed-package-manifest |
| @jridgewell/sourcemap-codec | 1.6.0 | MIT | installed-package-manifest |
| @jridgewell/trace-mapping | 0.3.31 | MIT | installed-package-manifest |
| @oxc-project/types | 0.153.0 | MIT | installed-package-manifest |
| @rolldown/binding-android-arm-eabi | 1.2.13 | MIT | lock-only |
| @rolldown/binding-android-arm64 | 1.2.13 | MIT | lock-only |
| @rolldown/binding-darwin-arm64 | 1.2.13 | MIT | lock-only |
| @rolldown/binding-darwin-x64 | 1.2.13 | MIT | lock-only |
| @rolldown/binding-freebsd-x64 | 1.2.13 | MIT | lock-only |
| @rolldown/binding-linux-arm-gnueabihf | 1.2.13 | MIT | lock-only |
| @rolldown/binding-linux-arm64-gnu | 1.2.13 | MIT | lock-only |
| @rolldown/binding-linux-arm64-musl | 1.2.13 | MIT | lock-only |
| @rolldown/binding-linux-ppc64-gnu | 1.2.13 | MIT | lock-only |
| @rolldown/binding-linux-s390x-gnu | 1.2.13 | MIT | lock-only |
| @rolldown/binding-linux-x64-gnu | 1.2.13 | MIT | installed-package-manifest |
| @rolldown/binding-linux-x64-musl | 1.2.13 | MIT | lock-only |
| @rolldown/binding-openharmony-arm64 | 1.2.13 | MIT | lock-only |
| @rolldown/binding-win32-arm64-msvc | 1.2.13 | MIT | lock-only |
| @rolldown/binding-win32-x64-msvc | 1.2.13 | MIT | lock-only |
| @rolldown/pluginutils | 1.0.1 | MIT | installed-package-manifest |
| @sveltejs/acorn-typescript | 1.0.13 | MIT | installed-package-manifest |
| @sveltejs/load-config | 0.2.3 | MIT | installed-package-manifest |
| @sveltejs/vite-plugin-svelte | 7.3.1 | MIT | installed-package-manifest |
| @types/estree | 1.0.9 | MIT | installed-package-manifest |
| @types/node | 26.6.5 | MIT | installed-package-manifest |
| acorn | 8.19.0 | MIT | installed-package-manifest |
| aria-query | 5.3.1 | Apache-2.0 | installed-package-manifest |
| axobject-query | 4.1.0 | Apache-2.0 | installed-package-manifest |
| chokidar | 4.0.3 | MIT | installed-package-manifest |
| clsx | 2.1.1 | MIT | installed-package-manifest |
| deepmerge | 4.3.1 | MIT | installed-package-manifest |
| detect-libc | 2.1.2 | Apache-2.0 | installed-package-manifest |
| devalue | 5.9.4 | MIT | installed-package-manifest |
| esm-env | 1.2.2 | MIT | installed-package-manifest |
| esrap | 2.4.0 | MIT | installed-package-manifest |
| fdir | 6.5.0 | MIT | installed-package-manifest |
| fsevents | 2.3.3 | MIT | lock-only |
| is-reference | 3.0.3 | MIT | installed-package-manifest |
| lightningcss | 1.33.0 | MPL-2.0 | installed-package-manifest |
| lightningcss-android-arm64 | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-darwin-arm64 | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-darwin-x64 | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-freebsd-x64 | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-linux-arm-gnueabihf | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-linux-arm64-gnu | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-linux-arm64-musl | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-linux-x64-gnu | 1.33.0 | MPL-2.0 | installed-package-manifest |
| lightningcss-linux-x64-musl | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-win32-arm64-msvc | 1.33.0 | MPL-2.0 | lock-only |
| lightningcss-win32-x64-msvc | 1.33.0 | MPL-2.0 | lock-only |
| locate-character | 3.0.0 | MIT | installed-package-manifest |
| magic-string | 0.30.21 | MIT | installed-package-manifest |
| magic-string | 1.4.3 | MIT | installed-package-manifest |
| mri | 1.2.0 | MIT | installed-package-manifest |
| nanoid | 3.3.20 | MIT | installed-package-manifest |
| obug | 2.2.1 | MIT | installed-package-manifest |
| picocolors | 1.1.1 | ISC | installed-package-manifest |
| picomatch | 4.0.7 | MIT | installed-package-manifest |
| postcss | 8.5.29 | MIT | installed-package-manifest |
| readdirp | 4.1.2 | MIT | installed-package-manifest |
| rolldown | 1.2.13 | MIT | installed-package-manifest |
| sade | 1.8.1 | MIT | installed-package-manifest |
| source-map-js | 1.2.2 | BSD-3-Clause | installed-package-manifest |
| svelte | 5.57.2 | MIT | installed-package-manifest |
| svelte-check | 4.7.6 | MIT | installed-package-manifest |
| tinyglobby | 0.2.17 | MIT | installed-package-manifest |
| typescript | 6.0.3 | Apache-2.0 | installed-package-manifest |
| undici-types | 8.9.0 | MIT | installed-package-manifest |
| vite | 8.3.4 | MIT | installed-package-manifest |
| vitefu | 1.1.3 | MIT | installed-package-manifest |
| zimmerframe | 1.1.5 | MIT | installed-package-manifest |

许可与声明原文另见[归档范围与缺项](DEPENDENCY_LICENSE_TEXTS.md)、[按包机器索引](dependency-license-texts.json)及[原文合集](THIRD_PARTY_LICENSE_TEXTS.txt)。本声明清单的排除项不替代独立原文归档范围。
