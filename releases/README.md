# 正式 AppImage 交付目录

每个正式版本使用独立二级目录：`releases/<版本>/`。同版本产物冻结后不覆盖；修正交付内容时递增版本。

版本目录包含 AppImage、`README.md`、`manifest.json`、`SHA256SUMS`、第三方许可材料和对应来源材料。构建中间文件、候选包和验证数据放 `.tools/`，不混入正式目录。

生成的版本目录不进入 Git；构建脚本、验证方法与交付记录保存在仓库。当前正式版本与回退基线见[STATUS](../STATUS.md)，启动与回退步骤见[使用指南](../docs/TRIAL.md)。
