# 当前 API 与资源夹具

当前保留的 JSON／图片用于 Rust、Electron API 管道和资源安全回归。旧业务 DOM 解析器已退役，其12份无消费者 HTML 夹具已删除；`yandere-lookup.html` 仍由 Rust lookup 负例验证 API 拒绝 HTML，不能据此恢复网页业务。

样本来源与脱敏范围保留在 Git 历史及对应[验证记录](../../docs/validation/README.md)。JSON 中的公开图片元数据不证明当前账号身份或媒体可用，不包含密码、Cookie 或认证材料，不充作生产离线数据。`viewer-animation.png` 是本项目生成的2×2 APNG拒绝用例，`session-jpeg-synthetic.jpg` 用于有界JPEG管道。
