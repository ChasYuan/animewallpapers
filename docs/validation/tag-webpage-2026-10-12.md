# M2-02／M2-10 网页标签补全（2026-10-12）

## 当前实现与证据

明确选择网页模式时，标签补全请求yande.re的tag页面，保持 `name=前缀*`、`order=count`、`limit=8`。三次匿名GET验证tat、fortune×与不存在前缀，均200，候选数8／1／0，见[证据](tag-webpage-source-2026-10-12.json)及[最小夹具](https://github.com/ChasYuan/animewallpaper/blob/ee16a9ed5e914ea66a06e2e788e7f5565e66c4ff/backend/fixtures/yandere-tag-page.html)。没有账号、写入或图片加载。

只解析#content内唯一highlightable表格及已验证的表头／五列行。候选名必须匹配前缀及post查询链接；edit ID正值、有界、唯一；数量有界、降序；Type文字与class必须一致。响应256KiB、候选8项、请求并发2、整体超时8秒，解析沿用既有后台线程和额度。挑战、登录、缺表、变更表头、非法行或解析失败不会视为空候选；只有完整结构内零行才为空结果。

一般／画师／作品／角色映射复用现有候选类型文案，未确认类型显示未知，不把投稿者标画师。计数是全站数量，不表示当前分级图片数。300ms防抖、至少两个字符、选择只改草稿、上下键／Enter／Esc与排除标签继续沿用原逻辑；路径切换撤销旧候选，正式搜索仍执行结构化查询与当前分级。Konachan保持禁用。

本轮只开放明确网页模式。自动模式继续API；API失败不会自动请求网页，用户可切换路径再试。自动回退属于尚未完成的双路径验收，不因此勾选M2-10。无新增依赖、账号权限或常驻浏览器。

## 检查

- Rust199项通过（160单元、9账号模拟、30查询契约）。新增两项覆盖真实普通／Unicode／空结果、未知类型、数量逆序、链接／类型／ID／表头变化、挑战／登录／缺结构、容量与前缀限制。
- 补全7项测试通过，更新既有禁用断言，验证网页可用、路径切换隔离、Konachan拒绝及销毁后的迟到响应。原Rust“未验证网页”断言在开放后失败，已改为保留Konachan两路径的无网络拒绝测试，复验全部通过。
- Svelte零错误／警告、Vite、严格全目标全特性Clippy、fmt和smoke脚本语法通过。普通Linux原生Release构建：`npm run tauri -- build --no-bundle -- --locked --offline`，产物 `.tools/target/release/anime-wallpaper`。
- tag-completion-api桌面冒烟已更新为切换网页后候选／类型显示及选择不自动提交，不再期待禁用文案；本轮未运行新桌面断言。先前WebView hidden限制仍保留，不将DOM夹具、合成前端测试或构建视为桌面通过。

## 未验收

自动失败回退、真实Rust HTTP到WebView完整链路、实体键盘／屏幕阅读器、更多前缀／类型、Konachan、GNOME／macOS／AppImage及完整性能预算仍缺。M2-02／M2-10保持未勾选。没有提交、推送、发布或更改宿主环境；临时完整响应已删除，仅保留脱敏结构与证据。

2026-10-12后续：自动模式已加入有限一次API→网页回退；原“仅明确网页模式”的记录保留为此前状态。新增边界与模拟证据见[回退记录](tag-fallback-2026-10-12.md)。
