# 正式 AppImage 交付目录

每个正式版本使用独立二级目录：`releases/<版本>/`。同版本产物冻结后不覆盖；修正交付内容时递增版本。

版本目录应包含 AppImage、`README.md`、`manifest.json`、`SHA256SUMS`、第三方许可材料和对应来源材料。构建中间文件、候选包和验证数据只放 `.tools/appimage-build/`，不混入正式目录。

生成的版本目录不进入 Git；构建脚本、验证方法、版本清单与交付记录保存在仓库。此前 `.tools/releases/` 下的 1.0.0 本机包保留为历史，不冒充兼容性修复后的正式包。
