# glib 0.18.5兼容安全补丁

GTK3／WebKitGTK绑定仍使用glib 0.18。此目录保留crates.io原发布的121个文件，仅在`glib/src/variant_iter.rs`回移上游两行可变out-pointer修复，不改公开API、版本、宿主库或其他依赖。

- 原发布包SHA-256：`233daaf6e83ae6a12a52055f568f9d7cf4671dabb78ff9560ab6da230ce00ee5`；逐文件原始摘要见[来源清单](glib-provenance.json)。
- 官方依据：[RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429.html)、[上游修复](https://github.com/gtk-rs/gtk-rs-core/commit/b5a4071e439bef2b5eea76c3aa25e5ae84839e34)。这是本地回移，不能宣称上游0.18.5已发布修复或忽略公告。
- 许可为MIT，原[LICENSE](glib/LICENSE)与[COPYRIGHT](glib/COPYRIGHT)随源保留。

离线校验：`python3 scripts/verify_vendor.py`；有原始发布包时用`--archive <glib-0.18.5.crate>`追加完整来源对照。校验拒绝补丁丢失、其他文件变化、额外文件和符号链接。CI保留校验和Linux优化迭代回归。未来GTK3绑定提供兼容官方修复时，复验后去除此patch与目录。
