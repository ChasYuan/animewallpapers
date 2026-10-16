# 依赖许可证声明清单

证据日期：2026-10-16。原始结构化记录见 [dependency-licenses.json](dependency-licenses.json)。

Rust范围为Linux x86_64、全部特性的已解析依赖闭包（含构建／测试依赖）；npm列出锁文件全部条目，区分已安装包清单与仅锁文件声明。按原文记录，未替项目选择双重许可，不表示所有依赖都会进入运行产物。

不包含系统WebKitGTK／GTK／驱动、其他目标Rust增量、完整许可全文与声明、发行许可选择或法律审视。应用Cargo清单当前未声明许可证；图标ISC只覆盖图标。完整发行审视仍待完成。

复现：先运行README中的离线元数据命令，再执行 `python3 scripts/collect_licenses.py --cargo-metadata .tools/runtime/license-metadata-security-vendor-2026-10-16.json`；输入锁摘要和包清单摘要保留。

## Rust（339条）

| 包 | 版本 | 原声明 | 证据 |
| --- | --- | --- | --- |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | 本地包清单 |
| aho-corasick | 1.1.5 | Unlicense OR MIT | 本地包清单 |
| alloc-no-stdlib | 3.0.0 | BSD-3-Clause | 本地包清单 |
| alloc-stdlib | 0.3.0 | BSD-3-Clause | 本地包清单 |
| anyhow | 1.0.104 | MIT OR Apache-2.0 | 本地包清单 |
| atk | 0.18.2 | MIT | 本地包清单 |
| atk-sys | 0.18.2 | MIT | 本地包清单 |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT | 本地包清单 |
| autocfg | 1.5.1 | Apache-2.0 OR MIT | 本地包清单 |
| base64 | 0.22.1 | MIT OR Apache-2.0 | 本地包清单 |
| base64 | 0.23.1 | MIT OR Apache-2.0 | 本地包清单 |
| bit-set | 0.8.0 | Apache-2.0 OR MIT | 本地包清单 |
| bit-vec | 0.8.0 | Apache-2.0 OR MIT | 本地包清单 |
| bitflags | 1.3.2 | MIT/Apache-2.0 | 本地包清单 |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | 本地包清单 |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 | 本地包清单 |
| brotli | 9.0.0 | BSD-3-Clause AND MIT | 本地包清单 |
| brotli-decompressor | 6.0.1 | BSD-3-Clause/MIT | 本地包清单 |
| bs58 | 0.5.1 | MIT/Apache-2.0 | 本地包清单 |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | 本地包清单 |
| byteorder | 1.5.0 | Unlicense OR MIT | 本地包清单 |
| byteorder-lite | 0.1.0 | Unlicense OR MIT | 本地包清单 |
| bytes | 1.12.1 | MIT | 本地包清单 |
| cairo-rs | 0.18.5 | MIT | 本地包清单 |
| cairo-sys-rs | 0.18.2 | MIT | 本地包清单 |
| camino | 1.2.6 | MIT OR Apache-2.0 | 本地包清单 |
| cargo-platform | 0.1.9 | MIT OR Apache-2.0 | 本地包清单 |
| cargo_metadata | 0.19.2 | MIT | 本地包清单 |
| cargo_toml | 1.0.1 | Apache-2.0 OR MIT | 本地包清单 |
| cc | 1.7.0 | MIT OR Apache-2.0 | 本地包清单 |
| cfb | 0.14.0 | MIT | 本地包清单 |
| cfg-expr | 0.15.8 | MIT OR Apache-2.0 | 本地包清单 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | 本地包清单 |
| cfg_aliases | 0.2.2 | MIT | 本地包清单 |
| chacha20 | 0.10.2 | MIT OR Apache-2.0 | 本地包清单 |
| chrono | 0.4.45 | MIT OR Apache-2.0 | 本地包清单 |
| cookie | 0.18.2 | MIT OR Apache-2.0 | 本地包清单 |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 | 本地包清单 |
| cpufeatures | 0.3.1 | MIT OR Apache-2.0 | 本地包清单 |
| crc32fast | 1.5.2 | MIT OR Apache-2.0 | 本地包清单 |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | 本地包清单 |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | 本地包清单 |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 | 本地包清单 |
| cssparser | 0.37.0 | MPL-2.0 | 本地包清单 |
| cssparser-macros | 0.7.1 | MPL-2.0 | 本地包清单 |
| ctor | 1.0.13 | Apache-2.0 OR MIT | 本地包清单 |
| darling | 0.24.1 | MIT | 本地包清单 |
| darling_core | 0.24.1 | MIT | 本地包清单 |
| darling_macro | 0.24.1 | MIT | 本地包清单 |
| dbus | 0.9.12 | Apache-2.0/MIT | 本地包清单 |
| defmt | 1.1.1 | MIT OR Apache-2.0 | 本地包清单 |
| defmt-macros | 1.1.1 | MIT OR Apache-2.0 | 本地包清单 |
| defmt-parser | 1.0.0 | MIT OR Apache-2.0 | 本地包清单 |
| deranged | 0.5.8 | MIT OR Apache-2.0 | 本地包清单 |
| derive_more | 2.1.1 | MIT | 本地包清单 |
| derive_more-impl | 2.1.1 | MIT | 本地包清单 |
| digest | 0.10.7 | MIT OR Apache-2.0 | 本地包清单 |
| dirs | 7.0.0 | MIT OR Apache-2.0 | 本地包清单 |
| dirs-sys | 0.5.0 | MIT OR Apache-2.0 | 本地包清单 |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 | 本地包清单 |
| dlopen2 | 0.8.2 | MIT | 本地包清单 |
| dlopen2_derive | 0.4.3 | MIT | 本地包清单 |
| dom_query | 0.28.0 | MIT | 本地包清单 |
| dpi | 0.1.2 | Apache-2.0 AND MIT | 本地包清单 |
| dtoa | 1.0.11 | MIT OR Apache-2.0 | 本地包清单 |
| dtoa-short | 0.3.5 | MPL-2.0 | 本地包清单 |
| dunce | 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 | 本地包清单 |
| dyn-clone | 1.0.20 | MIT OR Apache-2.0 | 本地包清单 |
| embed-resource | 3.0.12 | MIT | 本地包清单 |
| equivalent | 1.0.2 | Apache-2.0 OR MIT | 本地包清单 |
| erased-serde | 0.4.10 | MIT OR Apache-2.0 | 本地包清单 |
| fallible-iterator | 0.3.0 | MIT/Apache-2.0 | 本地包清单 |
| fallible-streaming-iterator | 0.1.9 | MIT/Apache-2.0 | 本地包清单 |
| fastrand | 2.5.0 | Apache-2.0 OR MIT | 本地包清单 |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | 本地包清单 |
| field-offset | 0.3.6 | MIT OR Apache-2.0 | 本地包清单 |
| find-msvc-tools | 0.1.14 | MIT OR Apache-2.0 | 本地包清单 |
| flate2 | 1.1.10 | MIT OR Apache-2.0 | 本地包清单 |
| fnv | 1.0.7 | Apache-2.0 / MIT | 本地包清单 |
| foldhash | 0.2.0 | Zlib | 本地包清单 |
| form_urlencoded | 1.2.2 | MIT OR Apache-2.0 | 本地包清单 |
| futures-channel | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-core | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-executor | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-io | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-sink | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-task | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| futures-util | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| gdk | 0.18.2 | MIT | 本地包清单 |
| gdk-pixbuf | 0.18.5 | MIT | 本地包清单 |
| gdk-pixbuf-sys | 0.18.0 | MIT | 本地包清单 |
| gdk-sys | 0.18.2 | MIT | 本地包清单 |
| gdkwayland-sys | 0.18.2 | MIT | 本地包清单 |
| gdkx11 | 0.18.2 | MIT | 本地包清单 |
| gdkx11-sys | 0.18.2 | MIT | 本地包清单 |
| generic-array | 0.14.7 | MIT | 本地包清单 |
| getrandom | 0.2.17 | MIT OR Apache-2.0 | 本地包清单 |
| getrandom | 0.3.4 | MIT OR Apache-2.0 | 本地包清单 |
| getrandom | 0.4.3 | MIT OR Apache-2.0 | 本地包清单 |
| gio | 0.18.4 | MIT | 本地包清单 |
| gio-sys | 0.18.1 | MIT | 本地包清单 |
| glib | 0.18.5 | MIT | 本地包清单／项目内上游安全回移（来源已核对） |
| glib-macros | 0.18.5 | MIT | 本地包清单 |
| glib-sys | 0.18.1 | MIT | 本地包清单 |
| glob | 0.3.4 | MIT OR Apache-2.0 | 本地包清单 |
| gobject-sys | 0.18.0 | MIT | 本地包清单 |
| gtk | 0.18.2 | MIT | 本地包清单 |
| gtk-sys | 0.18.2 | MIT | 本地包清单 |
| gtk3-macros | 0.18.2 | MIT | 本地包清单 |
| hashbrown | 0.12.3 | MIT OR Apache-2.0 | 本地包清单 |
| hashbrown | 0.17.1 | MIT OR Apache-2.0 | 本地包清单 |
| heck | 0.4.1 | MIT OR Apache-2.0 | 本地包清单 |
| heck | 0.5.0 | MIT OR Apache-2.0 | 本地包清单 |
| hex | 0.4.3 | MIT OR Apache-2.0 | 本地包清单 |
| html5ever | 0.39.0 | MIT OR Apache-2.0 | 本地包清单 |
| http | 1.5.0 | MIT OR Apache-2.0 | 本地包清单 |
| http-body | 1.1.0 | MIT | 本地包清单 |
| http-body-util | 0.1.5 | MIT | 本地包清单 |
| httparse | 1.10.1 | MIT OR Apache-2.0 | 本地包清单 |
| hyper | 1.12.0 | MIT | 本地包清单 |
| hyper-rustls | 0.27.10 | Apache-2.0 OR ISC OR MIT | 本地包清单 |
| hyper-util | 0.1.21 | MIT | 本地包清单 |
| iana-time-zone | 0.1.65 | MIT OR Apache-2.0 | 本地包清单 |
| ico | 0.5.0 | MIT | 本地包清单 |
| icu_collections | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_locale_core | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_normalizer | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_normalizer_data | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_properties | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_properties_data | 2.3.0 | Unicode-3.0 | 本地包清单 |
| icu_provider | 2.3.1 | Unicode-3.0 | 本地包清单 |
| ident_case | 1.0.1 | MIT/Apache-2.0 | 本地包清单 |
| idna | 1.1.0 | MIT OR Apache-2.0 | 本地包清单 |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT | 本地包清单 |
| image | 0.25.10 | MIT OR Apache-2.0 | 本地包清单 |
| indexmap | 1.9.3 | Apache-2.0 OR MIT | 本地包清单 |
| indexmap | 2.14.2 | Apache-2.0 OR MIT | 本地包清单 |
| infer | 0.22.0 | MIT | 本地包清单 |
| ipnet | 2.12.2 | MIT OR Apache-2.0 | 本地包清单 |
| itoa | 1.0.18 | MIT OR Apache-2.0 | 本地包清单 |
| javascriptcore-rs | 1.1.2 | MIT | 本地包清单 |
| javascriptcore-rs-sys | 1.1.1 | MIT | 本地包清单 |
| jiff | 0.2.38 | Unlicense OR MIT | 本地包清单 |
| jiff-core | 0.1.1 | Unlicense OR MIT | 本地包清单 |
| json-patch | 4.2.0 | MIT/Apache-2.0 | 本地包清单 |
| jsonptr | 0.7.1 | MIT OR Apache-2.0 | 本地包清单 |
| keyboard-types | 0.8.3 | MIT OR Apache-2.0 | 本地包清单 |
| libappindicator | 0.9.0 | Apache-2.0 OR MIT | 本地包清单 |
| libappindicator-sys | 0.9.0 | Apache-2.0 OR MIT | 本地包清单 |
| libc | 0.2.190 | MIT OR Apache-2.0 | 本地包清单 |
| libdbus-sys | 0.2.7 | Apache-2.0/MIT | 本地包清单 |
| libloading | 0.7.4 | ISC | 本地包清单 |
| libsqlite3-sys | 0.38.2 | MIT | 本地包清单 |
| litemap | 0.8.3 | Unicode-3.0 | 本地包清单 |
| lock_api | 0.4.14 | MIT OR Apache-2.0 | 本地包清单 |
| log | 0.4.34 | MIT OR Apache-2.0 | 本地包清单 |
| lru-slab | 0.1.3 | MIT OR Apache-2.0 OR Zlib | 本地包清单 |
| markup5ever | 0.39.0 | MIT OR Apache-2.0 | 本地包清单 |
| md-5 | 0.10.6 | MIT OR Apache-2.0 | 本地包清单 |
| memchr | 2.8.3 | Unlicense OR MIT | 本地包清单 |
| memoffset | 0.9.1 | MIT | 本地包清单 |
| mime | 0.3.17 | MIT OR Apache-2.0 | 本地包清单 |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | 本地包清单 |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | 本地包清单 |
| mio | 1.2.4 | MIT | 本地包清单 |
| moxcms | 0.8.1 | BSD-3-Clause OR Apache-2.0 | 本地包清单 |
| muda | 0.20.0 | Apache-2.0 OR MIT | 本地包清单 |
| new_debug_unreachable | 1.0.6 | MIT | 本地包清单 |
| num-conv | 0.2.2 | MIT OR Apache-2.0 | 本地包清单 |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | 本地包清单 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | 本地包清单 |
| option-ext | 0.2.0 | MPL-2.0 | 本地包清单 |
| pango | 0.18.3 | MIT | 本地包清单 |
| pango-sys | 0.18.0 | MIT | 本地包清单 |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 | 本地包清单 |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 | 本地包清单 |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | 本地包清单 |
| phf | 0.13.1 | MIT | 本地包清单 |
| phf_codegen | 0.13.1 | MIT | 本地包清单 |
| phf_generator | 0.13.1 | MIT | 本地包清单 |
| phf_macros | 0.13.1 | MIT | 本地包清单 |
| phf_shared | 0.13.1 | MIT | 本地包清单 |
| pin-project-lite | 0.2.17 | Apache-2.0 OR MIT | 本地包清单 |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 | 本地包清单 |
| plist | 1.10.1 | MIT | 本地包清单 |
| png | 0.17.16 | MIT OR Apache-2.0 | 本地包清单 |
| png | 0.18.1 | MIT OR Apache-2.0 | 本地包清单 |
| potential_utf | 0.1.6 | Unicode-3.0 | 本地包清单 |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 | 本地包清单 |
| precomputed-hash | 0.1.1 | MIT | 本地包清单 |
| proc-macro-crate | 1.3.1 | MIT OR Apache-2.0 | 本地包清单 |
| proc-macro-crate | 2.0.2 | MIT OR Apache-2.0 | 本地包清单 |
| proc-macro-error | 1.0.4 | MIT OR Apache-2.0 | 本地包清单 |
| proc-macro-error-attr | 1.0.4 | MIT OR Apache-2.0 | 本地包清单 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | 本地包清单 |
| pxfm | 0.1.30 | BSD-3-Clause OR Apache-2.0 | 本地包清单 |
| quick-xml | 0.42.0 | MIT | 本地包清单 |
| quinn | 0.11.12 | MIT OR Apache-2.0 | 本地包清单 |
| quinn-proto | 0.11.19 | MIT OR Apache-2.0 | 本地包清单 |
| quinn-udp | 0.5.16 | MIT OR Apache-2.0 | 本地包清单 |
| quote | 1.0.47 | MIT OR Apache-2.0 | 本地包清单 |
| rand | 0.10.3 | MIT OR Apache-2.0 | 本地包清单 |
| rand_core | 0.10.1 | MIT OR Apache-2.0 | 本地包清单 |
| rand_pcg | 0.10.2 | MIT OR Apache-2.0 | 本地包清单 |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib | 本地包清单 |
| ref-cast | 1.0.27 | MIT OR Apache-2.0 | 本地包清单 |
| ref-cast-impl | 1.0.27 | MIT OR Apache-2.0 | 本地包清单 |
| regex | 1.13.1 | MIT OR Apache-2.0 | 本地包清单 |
| regex-automata | 0.4.18 | MIT OR Apache-2.0 | 本地包清单 |
| regex-syntax | 0.8.11 | MIT OR Apache-2.0 | 本地包清单 |
| reqwest | 0.12.28 | MIT OR Apache-2.0 | 本地包清单 |
| ring | 0.17.14 | Apache-2.0 AND ISC | 本地包清单 |
| rusqlite | 0.40.2 | MIT | 本地包清单 |
| rustc-hash | 2.1.3 | Apache-2.0 OR MIT | 本地包清单 |
| rustc_version | 0.4.1 | MIT OR Apache-2.0 | 本地包清单 |
| rustls | 0.23.46 | Apache-2.0 OR ISC OR MIT | 本地包清单 |
| rustls-pki-types | 1.15.1 | MIT OR Apache-2.0 | 本地包清单 |
| rustls-webpki | 0.103.15 | ISC | 本地包清单 |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 | 本地包清单 |
| same-file | 1.0.6 | Unlicense/MIT | 本地包清单 |
| schemars | 0.8.22 | MIT | 本地包清单 |
| schemars | 0.9.0 | MIT | 本地包清单 |
| schemars | 1.2.2 | MIT | 本地包清单 |
| schemars_derive | 0.8.22 | MIT | 本地包清单 |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 | 本地包清单 |
| selectors | 0.38.0 | MPL-2.0 | 本地包清单 |
| semver | 1.0.28 | MIT OR Apache-2.0 | 本地包清单 |
| serde | 1.0.229 | MIT OR Apache-2.0 | 本地包清单 |
| serde-untagged | 0.1.9 | MIT OR Apache-2.0 | 本地包清单 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | 本地包清单 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | 本地包清单 |
| serde_derive_internals | 0.29.1 | MIT OR Apache-2.0 | 本地包清单 |
| serde_json | 1.0.151 | MIT OR Apache-2.0 | 本地包清单 |
| serde_repr | 0.1.21 | MIT OR Apache-2.0 | 本地包清单 |
| serde_spanned | 0.6.9 | MIT OR Apache-2.0 | 本地包清单 |
| serde_spanned | 1.1.2 | MIT OR Apache-2.0 | 本地包清单 |
| serde_urlencoded | 0.7.1 | MIT/Apache-2.0 | 本地包清单 |
| serde_with | 3.24.0 | MIT OR Apache-2.0 | 本地包清单 |
| serde_with_macros | 3.24.0 | MIT OR Apache-2.0 | 本地包清单 |
| serialize-to-javascript | 0.1.2 | MIT OR Apache-2.0 | 本地包清单 |
| serialize-to-javascript-impl | 0.1.2 | MIT OR Apache-2.0 | 本地包清单 |
| servo_arc | 0.4.3 | MIT OR Apache-2.0 | 本地包清单 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 | 本地包清单 |
| shlex | 2.0.1 | MIT OR Apache-2.0 | 本地包清单 |
| simd-adler32 | 0.3.10 | MIT | 本地包清单 |
| siphasher | 1.0.4 | MIT OR Apache-2.0 | 本地包清单 |
| slab | 0.4.12 | MIT | 本地包清单 |
| smallvec | 1.16.3 | MIT OR Apache-2.0 | 本地包清单 |
| socket2 | 0.6.5 | MIT OR Apache-2.0 | 本地包清单 |
| soup3 | 0.5.0 | MIT | 本地包清单 |
| soup3-sys | 0.5.0 | MIT | 本地包清单 |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | 本地包清单 |
| string_cache | 0.9.0 | MIT OR Apache-2.0 | 本地包清单 |
| string_cache_codegen | 0.6.1 | MIT OR Apache-2.0 | 本地包清单 |
| strsim | 0.11.1 | MIT | 本地包清单 |
| subtle | 2.6.1 | BSD-3-Clause | 本地包清单 |
| syn | 1.0.109 | MIT OR Apache-2.0 | 本地包清单 |
| syn | 2.0.119 | MIT OR Apache-2.0 | 本地包清单 |
| syn | 3.0.7 | MIT OR Apache-2.0 | 本地包清单 |
| sync_wrapper | 1.0.2 | Apache-2.0 | 本地包清单 |
| synstructure | 0.14.0 | MIT | 本地包清单 |
| system-deps | 6.2.2 | MIT OR Apache-2.0 | 本地包清单 |
| tao | 0.37.1 | Apache-2.0 | 本地包清单 |
| target-lexicon | 0.12.16 | Apache-2.0 WITH LLVM-exception | 本地包清单 |
| tauri | 2.12.2 | Apache-2.0 OR MIT | 本地包清单 |
| tauri-build | 2.7.1 | Apache-2.0 OR MIT | 本地包清单 |
| tauri-codegen | 2.7.1 | Apache-2.0 OR MIT | 本地包清单 |
| tauri-macros | 2.7.1 | Apache-2.0 OR MIT | 本地包清单 |
| tauri-runtime | 2.12.1 | Apache-2.0 OR MIT | 本地包清单 |
| tauri-runtime-wry | 2.12.1 | Apache-2.0 OR MIT | 本地包清单 |
| tauri-utils | 2.10.1 | Apache-2.0 OR MIT | 本地包清单 |
| tauri-winres | 0.3.6 | MIT | 本地包清单 |
| tendril | 0.5.1 | MIT OR Apache-2.0 | 本地包清单 |
| thiserror | 1.0.69 | MIT OR Apache-2.0 | 本地包清单 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | 本地包清单 |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 | 本地包清单 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | 本地包清单 |
| time | 0.3.55 | MIT OR Apache-2.0 | 本地包清单 |
| time-core | 0.1.9 | MIT OR Apache-2.0 | 本地包清单 |
| time-macros | 0.2.32 | MIT OR Apache-2.0 | 本地包清单 |
| tinystr | 0.8.4 | Unicode-3.0 | 本地包清单 |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT | 本地包清单 |
| tokio | 1.53.2 | MIT | 本地包清单 |
| tokio-macros | 2.7.2 | MIT | 本地包清单 |
| tokio-rustls | 0.26.6 | MIT OR Apache-2.0 | 本地包清单 |
| tokio-util | 0.7.20 | MIT | 本地包清单 |
| toml | 0.8.2 | MIT OR Apache-2.0 | 本地包清单 |
| toml | 1.1.8+spec-1.1.0 | MIT OR Apache-2.0 | 本地包清单 |
| toml_datetime | 0.6.3 | MIT OR Apache-2.0 | 本地包清单 |
| toml_datetime | 1.1.2+spec-1.1.0 | MIT OR Apache-2.0 | 本地包清单 |
| toml_edit | 0.19.15 | MIT OR Apache-2.0 | 本地包清单 |
| toml_edit | 0.20.2 | MIT OR Apache-2.0 | 本地包清单 |
| toml_parser | 1.1.5+spec-1.1.0 | MIT OR Apache-2.0 | 本地包清单 |
| toml_writer | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | 本地包清单 |
| tower | 0.5.3 | MIT | 本地包清单 |
| tower-http | 0.6.11 | MIT | 本地包清单 |
| tower-layer | 0.3.3 | MIT | 本地包清单 |
| tower-service | 0.3.3 | MIT | 本地包清单 |
| tracing | 0.1.44 | MIT | 本地包清单 |
| tracing-core | 0.1.36 | MIT | 本地包清单 |
| tray-icon | 0.25.1 | MIT OR Apache-2.0 | 本地包清单 |
| try-lock | 0.2.5 | MIT | 本地包清单 |
| typeid | 1.0.3 | MIT OR Apache-2.0 | 本地包清单 |
| typenum | 1.20.1 | MIT OR Apache-2.0 | 本地包清单 |
| unicode-ident | 1.0.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | 本地包清单 |
| untrusted | 0.9.0 | ISC | 本地包清单 |
| url | 2.5.8 | MIT OR Apache-2.0 | 本地包清单 |
| urlpattern | 0.6.0 | MIT | 本地包清单 |
| utf8_iter | 1.0.4 | Apache-2.0 OR MIT | 本地包清单 |
| uuid | 1.28.0 | Apache-2.0 OR MIT | 本地包清单 |
| vcpkg | 0.2.15 | MIT/Apache-2.0 | 本地包清单 |
| version-compare | 0.2.1 | MIT | 本地包清单 |
| version_check | 0.9.5 | MIT/Apache-2.0 | 本地包清单 |
| walkdir | 2.5.0 | Unlicense/MIT | 本地包清单 |
| want | 0.3.2 | MIT | 本地包清单 |
| web-time | 1.1.0 | MIT OR Apache-2.0 | 本地包清单 |
| web_atoms | 0.2.6 | MIT OR Apache-2.0 | 本地包清单 |
| webkit2gtk | 2.0.2 | MIT | 本地包清单 |
| webkit2gtk-sys | 2.0.2 | MIT | 本地包清单 |
| webpki-roots | 1.0.9 | CDLA-Permissive-2.0 | 本地包清单 |
| winnow | 0.5.40 | MIT | 本地包清单 |
| winnow | 1.0.4 | MIT | 本地包清单 |
| writeable | 0.6.4 | Unicode-3.0 | 本地包清单 |
| wry | 0.57.0 | Apache-2.0 OR MIT | 本地包清单 |
| x11 | 2.21.0 | MIT | 本地包清单 |
| x11-dl | 2.21.0 | MIT | 本地包清单 |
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

## npm（86条）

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
| @tauri-apps/api | 2.12.2 | Apache-2.0 OR MIT | installed-package-manifest |
| @tauri-apps/cli | 2.12.1 | Apache-2.0 OR MIT | installed-package-manifest |
| @tauri-apps/cli-darwin-arm64 | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-darwin-x64 | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-linux-arm-gnueabihf | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-linux-arm64-gnu | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-linux-arm64-musl | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-linux-riscv64-gnu | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-linux-x64-gnu | 2.12.1 | Apache-2.0 OR MIT | installed-package-manifest |
| @tauri-apps/cli-linux-x64-musl | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-win32-arm64-msvc | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-win32-ia32-msvc | 2.12.1 | Apache-2.0 OR MIT | lock-only |
| @tauri-apps/cli-win32-x64-msvc | 2.12.1 | Apache-2.0 OR MIT | lock-only |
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
