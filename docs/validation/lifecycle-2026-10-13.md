# 同一数据目录单实例与崩溃重开（2026-10-13）

M5-02／03；本机CachyOS、KDE Wayland、x86_64，进程X11／DMABUF兼容变量，专用XDG目录，未更改宿主设置。普通二进制直接运行也保护同一数据目录，原启动器锁继续保留。

## 实现与边界

Tauri解析app_data_dir后、数据库线程／下载恢复／主窗口显示之前，取得固定`.instance.lock`的非阻塞排他锁；File交由App状态持有至进程退出，文件保留不删除／不改写内容。新文件create_new保证不覆写；既有锁只读写打开、不create／truncate，拒绝链接／非常规文件；Unix复核device／inode／单硬链接，目录别名经canonicalize指向同一锁。Unix新目录0700、新锁0600，既有目录权限不变，不设置宿主共享目录。实现使用项目Rust1.99已有[标准库File::try_lock](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock)，不同句柄／进程相互排斥、句柄关闭后释放；不是依赖PID文件或删除陈旧锁。

本机同一数据目录的第二次启动拒绝并提示返回已有窗口，以退出码1结束，数据库／恢复队列不启动；不同独立数据目录允许各自启动。主窗口初始隐藏，取得保护及本地模块准备后显示；未实现把已有窗口自动前置／激活或窗口位置恢复。锁保护合作应用实例，不宣称能阻止用户手动替换锁文件、编辑数据库、网络文件系统或全部恶意同用户操作。其他平台尚无实机验收。

## 证据

4项Rust风险通过：同目录拒绝／独立目录／释放后重开、既有内容／无效路径保留、链接拒绝／目录别名共锁、新目录／锁私有且原目录权限不改。395项完整Rust、类型0错误／警告、fmt及全目标／全特性严格Clippy通过；前端73项／工具12项沿用本阶段未变化范围的结果。

- `python3 scripts/measure_instance.py --output .tools/runtime/instance-2026-10-13-r2`：[smoke回执](instance-smoke-2026-10-13.json)。独立可见DOM／预览解码及恢复队列就绪后，在测试SQLite写入合成未决记录和本次专用临时文件；重复进程退出1、不加载页面、原进程继续、记录及临时／锁文件不变。只SIGKILL本采样器创建的首个进程组；第三进程不删锁重开，可见DOM就绪，原未决记录只在此次合法启动暂停，临时文件保留。
- 第一批隔离测试已证明数据保护，但Tauri2.12.2的Ready事件会panic setup错误，重复退出101。核查本地Tauri源码后改为AppHandle正常exit(1)，返回Ok结束准备，smoke页面钩子也要求取得锁；r2全部复验通过，未把第一次算作通过。
- 恢复普通Release后，`python3 scripts/measure_instance.py --native --output .tools/runtime/instance-native-2026-10-13`：[普通构建回执](instance-native-2026-10-13.json)。通过已有xprop只读窗口ID／PID，匹配本次PID后检查WM_STATE Normal，不读其他应用标题／内容；另等SQLite表与恢复状态就绪。重复进程退出1且未决行保持，首进程继续，强制结束后重开成功、合成未决转paused、临时文件保留。此模式没有smoke页面信号，duplicate_page_started保留null；窗口托管状态不能证明像素／实体交互／性能。

两批均保留测试二进制副本／哈希、日志／独立数据；普通Release已恢复。原进程及用户数据未被读取或终止，无新增依赖／全局安装。SIGKILL只证明这次未决记录／文件／锁恢复，不代表写盘中掉电／全数据库损坏恢复。M5-02整项保持未勾选：完整备份升级、窗口恢复、关闭任务保存、安全存储／平台和发行边界仍缺。
