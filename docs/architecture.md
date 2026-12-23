# 架构与接口清单

## 1. 分层结构

```
┌──────────────────────────── UI 层（仅 bin：src/ui/*，依赖 eframe/egui）────────────────────────────┐
│ app.rs      应用状态、布局、eframe::App 生命周期                                                      │
│ header.rs   顶栏：标题、主按钮、立即扫描、倒计时、状态胶囊                                             │
│ settings.rs 左侧设置表单                                                                              │
│ logs.rs     右侧统计卡 + 日志面板（筛选、虚拟滚动、导出/打开目录）                                       │
│ log_table.rs 日志表格表头与单行绘制                                                                    │
│ actions.rs  交互动作：校验/保存/启动/暂停/扫描/导出/事件排空/自动保存                                    │
│ cards.rs / widgets.rs / theme.rs  自绘控件、组件与设计令牌                                             │
└──────────────────────────────────────────────────────────────────────────────────────────────────────┘
                │ Command（mpsc）                             ▲ WorkerEvent（mpsc）
                ▼                                             │
┌──────────────────────── 调度层 src/worker.rs ────────────────────────────────────────────────────────┐
│ 独立后台线程：串行执行扫描；固定延迟调度；暂停/立即扫描/更新配置/退出 均通过指令消息                 │
└──────────────────────────────────────────────────────────────────────────────────────────────────────┘
                │ egui::Context 克隆、托盘命令标志                 ▲ 菜单命令（显示主界面 / 关于 / 退出）
                ▼                                                │
┌──────────────────────── 桌面集成层（bin：src/tray/、build.rs）────────────────────────────────────────┐
│ tray/mod.rs   TrayHandle：托盘线程生命周期、最小化→隐藏判定、关于/退出标志、主窗口恢复、open_url          │
│ tray/window.rs 隐藏托盘窗口与消息循环、LoadImageW 读取 exe 图标资源、Shell_NotifyIconW、TrackPopupMenu   │
│ build.rs      把 assets/icon.ico 编码为 COFF .rsrc 目标文件并链接进 exe（无需 windres）                  │
│ uitest.rs     仅 feature = "uitest"：egui 帧截图导出，用于自动化界面验收                               │
└──────────────────────────────────────────────────────────────────────────────────────────────────────┘
                │ 调用
                ▼
┌──────────────────────── 核心库 src/{engine,fsops,matcher,state,config,logging,paths}.rs ──────────────┐
│ config  配置读写、语法校验、运行期路径解析（防自复制）                                                 │
│ matcher 扩展名过滤、时间规则、路径比较键/相对路径工具                                                  │
│ fsops   目录收集（迭代、不跟符号链接、错误降级为 warnings）、原子复制                                     │
│ state   去重指纹与跳过规则、JSON 持久化                                                               │
│ engine  单轮扫描编排：解析配置 → 收集 → 去重 → 复制/记录 → 写日志 → 返回摘要与记录                        │
│ logging 按天 JSONL 追加、统计聚合、按天加载、文本导出、历史日志保留期清理（默认 30 天）           │
│ paths   数据目录发现、默认目标目录、原子写文件、资源管理器打开                                           │
└──────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

依赖方向严格单向：`ui → {tray, worker} → {engine, config, fsops, matcher, state, logging, paths}`，核心库不依赖 GUI 与 Win32，可在无界面环境下测试；平台相关代码集中在 bin 的 `tray` 模块与 `build.rs`。

## 1.1 托盘与窗口生命周期

- `tray::TrayHandle::init(ctx)` 在 `FilePulseApp::new` 中调用：启动名为 `filepulse-tray` 的线程，创建隐藏窗口类 `FilePulseTrayWindow`，并 `Shell_NotifyIconW(NIM_ADD)` 注册托盘图标（图标取自 exe 内 `RT_GROUP_ICON` 资源 ID 1；`TaskbarCreated` 消息触发重新注册）。
- 托盘菜单：左键/右键点击托盘回调（`WM_TRAY`）弹出 `TrackPopupMenu`，命令 ID 为 `1=显示主界面 / 2=关于 / 3=退出程序`，最终走同一个 `handle_command`（自动化验证也用 `WM_COMMAND` 投递相同 ID）。
- 最小化到托盘：UI 线程 `handle_tray` 每帧检查 `IsIconic(main) && IsWindowVisible(main)`，成立则 `ShowWindow(SW_HIDE)`；此后 egui 不再出帧，但后台工作线程继续扫描写日志。无额外状态位，下次恢复后条件自然失效。
- 恢复：托盘线程直接 `ShowWindow(SW_RESTORE/SW_SHOW) + SetForegroundWindow(main)` 并 `ctx.request_repaint()`；隐藏期间 egui 队列里累积的 `WorkerEvent` 在恢复后的首帧被 `drain_events` 一次性处理。
- 「关于」：托盘线程恢复窗口后置 `about` 标志，UI 线程 `take_about()` 后由 `ui::about::show` 绘制居中对话框；「退出程序」先恢复窗口再置 `quit` 标志（保证 UI 线程能处理 `ViewportCommand::Close` 并触发 `on_exit` 写退出日志），`on_exit` 调 `TrayHandle::shutdown()` 投递 `WM_CLOSE` 给托盘窗口并 join 线程，线程退出前 `NIM_DELETE` + `DestroyIcon`。
- 图标资源链：`assets/icon.png` → `tools/make_assets.py` → `assets/icon.rgba`（`theme::app_icon` 窗口图标、`theme::logo_texture` 顶栏/关于 Logo）+ `assets/icon.ico`（`build.rs` 生成 `.rsrc` COFF 对象链接进 exe，托盘 `LoadImageW` 从 exe 资源加载）。

## 2. 数据流

1. `AppPaths::discover(args)` 确定数据目录，`Config::load` 读取配置，`Engine::new` 读取去重状态并回放当日日志（`logging::load_day`）；`worker_main` 启动时先调用 `logging::prune_logs` 清理超过 30 天的按天日志，并把说明写入当天日志。
2. UI 通过 `WorkerHandle::send(Command)` 下发 `Start / Update / Pause / ScanNow / Shutdown`。
3. 工作线程每轮：`Engine::scan(&Config)` → 返回 `ScanOutcome{summary, records}`；每条记录先 `DailyLogger::append` 追加 JSONL，再以 `WorkerEvent::Record` 发给 UI；扫描前后发送 `WorkerEvent::Status(WorkerStatus)`。
4. UI 通过 `WorkerHandle::try_recv` 排空事件，更新 `records`（`VecDeque`，最新在前，上限 2000 条）与 `DailyStats`/`DailyTotals`；配置与状态由核心库原子写入 `config.json` / `state.json`。
5. 跨日：`actions::check_rollover` 发现本地日期变化时重新 `load_day`，统计口径切换为新的一天；后台首次向新日期写日志时 `DailyLogger::append` 自动清理过期按天日志。
6. 日志保留：`prune_logs` 只删除 `logs/` 顶层严格匹配 `YYYY-MM-DD.jsonl` 的普通文件，保留 `today` 及之前 29 天（共 30 天）；其他文件、子目录与符号链接跳过，删除失败记录在 `PruneReport::failed` 中不影响监控。

## 3. 公开接口清单（稳定契约）

### 3.1 核心库（`src/lib.rs` 导出）

| 模块 | 对外契约 | 说明 |
| --- | --- | --- |
| `paths` | `AppPaths{at, discover, root, config_file, state_file, logs_dir, ensure}`、`default_destination()`、`clean_path(&Path)`、`atomic_write(&Path, &[u8])`、`open_in_explorer(&Path)` | 数据目录与文件系统基础设施；`atomic_write` 采用同目录临时文件 + 重命名。 |
| `config` | `Config`（`load/save/time_rule/extension_filter/*_summary/validate_syntax/resolve`）、`ResolvedConfig`、常量 `MIN/MAX_INTERVAL_SECS`、`MIN/MAX_LATEST_MINUTES` | `validate_syntax` 不触碰文件系统；`resolve` 才创建目标目录并做完整路径安全校验（复制目录位于源目录内部时返回固定文案，由私有常量 `COPY_DIR_INSIDE_SOURCE` 提供）。 |
| `matcher` | `ExtensionFilter{parse,is_all,count,matches,summary}`、`TimeRule{new,matches,summary}`、`path_key`、`display_relative`、`join_relative` | 规则纯函数，无 I/O。 |
| `fsops` | `collect_files(root, &ExtensionFilter, &TimeRule, now) -> Collected`、`copy_atomic(src, dst) -> Result<CopyOutcome, CopyFailure>` | 收集阶段单目录读取失败不致命，汇总为 `warnings`。 |
| `state` | `FileSig::from_modified`、`CopyState{load,save,should_skip,mark_copied,mark_detected,len,is_empty}` | 状态损坏时备份 `.bak` 并由 `Engine::new` 重建。 |
| `logging` | `DailyLogger{new,logs_dir,append}`、`DailyStats{add,avg_copy_us}`、`load_day`、`day_path`、`export_day_text`、`render_day_text`、`format_size`、`format_secs`、`prune_logs(logs_dir, today, keep_days) -> PruneReport`、`PruneReport{removed, failed, removed_count, to_notice}`、`LOG_RETENTION_DAYS`、`LogRecord{new,at,duration_us,size_bytes,scan_no,source,destination,time_text,detail_text}`、`LogLevel`、`LogKind` | JSONL 追加写；`load_day` 统计基于全部记录、展示可限条数；`DailyLogger::append` 在首次写入/跨日新建文件时调用 `prune_logs` 自动清理过期日志；`worker` 启动时显式清理并用 `PruneReport::to_notice` 在工作日志中留痕。 |
| `engine` | `Engine::new(state_path, logs_dir) -> (Engine, Vec<LogRecord>)`、`scan(&Config) -> ScanOutcome`、`logger_mut`、`scan_seq`、`ScanSummary`、`ScanOutcome` | 唯一修改去重状态的入口；扫描失败以记录/摘要返回，不 panic。 |
| `worker` | `WorkerHandle{spawn, send, try_recv, recv_timeout}`、`Command`、`WorkerEvent`、`WorkerStatus` | 线程生命周期由 `Command::Shutdown` 结束，退出时写 `lifecycle` 日志。 |

### 3.1.1 桌面集成层（bin）

| 模块 | 对外契约 | 说明 |
| --- | --- | --- |
| `tray` | `APP_TITLE`、`TrayHandle::{init, hide_if_minimized, take_about, take_quit, shutdown}`、`open_url(&str)` | `init` 失败返回 `None`，不影响监控主功能；`hide_if_minimized` 由 UI 每帧轮询调用；`take_about/take_quit` 为非阻塞标志位；`shutdown` 必须在 `on_exit` 调用。 |
| `ui::about` | `show(ctx, app)`、常量 `AUTHOR = "牛哲"`、`BLOG = "blog.wcld.top"` | 居中对话框，受 `app.show_about` 控制；`Esc`/「确定」/标题栏关闭。 |
| `ui::theme` | `app_icon() -> egui::IconData`、`logo_texture(&Context) -> TextureHandle`、`LOGO_SIZE` | 图标像素来自编译期嵌入的 `assets/icon.rgba`。 |
| `uitest`（feature） | `tick(&Context)` | 仅 `--features uitest` 编译，读取 `FILEPULSE_UITEST_DIR` 输出 `shot_NNN.bmp`；不进入发布构建。 |

### 3.2 持久化格式

- `config.json`：`Config` 的 JSON，字段缺省由 `serde(default)` 回退到默认值，向后兼容。
- `state.json`：`{"entries": {<path_key>: {"sig": {mtime_secs, mtime_nanos, size}, "copied": bool, "dest_path": string?}}}`，`path_key` 在 Windows 下为小写路径。
- `logs/YYYY-MM-DD.jsonl`：只追加；每行 `LogRecord`，详见 README「日志格式」；自动保留最近 30 天（`LOG_RETENTION_DAYS`），超期文件在启动与跨日时由 `prune_logs` 删除。

### 3.3 错误约定

- 核心库面向调用的错误统一为携带中文上下文的 `String`/`io::Error`；错误不吞掉，扫描中止原因写入 `ScanSummary.error` 与 error 级日志。
- UI 通过 `Alert{kind, text, sticky}` 展示：配置非法、导出失败、打开目录失败为 error；保存/启动类提示为 success/info。
- 所有写文件（config/state/export/日志附加）均不破坏既有内容：日志按行追加，其余经 `atomic_write`。

## 4. 并发与调度模型

- 单后台线程串行执行所有扫描与复制，天然避免同一状态文件的多写者竞争；UI 线程只读写自身内存副本与消息通道。
- `WorkerHandle::send` 使用 `mpsc::Sender`；UI 每帧 `try_recv` 排空事件；`recv_timeout` 供测试同步等待。
- 调度采用「扫描完成后固定延迟」：`next_scan_epoch_ms` 在扫描结束后设置为 `now + interval`，避免慢扫描造成堆积。暂停期间清除下次扫描时间，手动 `ScanNow` 不改变暂停态。

## 5. 扩展点（面向已确认路线图，当前保持最小实现）

| 扩展方向 | 现有接入点 | 预留方式 |
| --- | --- | --- |
| 多个监控源/多套规则 | `Config` 为单个源；`Engine::scan(&Config)` 可改为接收规则列表（`Vec<ResolvedConfig>`），`ScanSummary` 已按轮次聚合。 | 新增字段用 `#[serde(default)]`，保持旧配置可读；UI 设置表单以 `Config` 为唯一数据源。 |
| 新的匹配条件（如文件大小、文件名关键字） | `matcher.rs` 中 `ExtensionFilter` / `TimeRule` 均为独立纯函数结构；`collect_files` 接收二者作为条件。 | 为新条件新增独立结构并在 `fsops::collect_files` 组合，不影响 `TimeRule` 语义。 |
| 新的日志类型/统计维度 | `LogKind` / `LogLevel` 枚举、`DailyStats::add`、`record_passes_filter` 与 `log_table::badge_style`。 | 扩展枚举并在 `label()`、徽标映射、筛选器补齐分支（编译器会强制穷尽匹配）。 |
| 文件传输策略替换（如哈希校验、断点续传） | `fsops::copy_atomic` 是唯一复制入口，`Engine` 只依赖 `Result<CopyOutcome, CopyFailure>`。 | 在 `fsops` 内替换实现或新增函数并在 `Engine` 选择策略。 |
| 定时/事件触发以外的调度 | `worker.rs` 的 `Command` 枚举与 `perform_scan` 是唯一调度入口。 | 新增 `Command` 变体并在线程事件循环处理；`WorkerStatus` 增加字段时保持 `#[derive(Default)]` 兼容。 |
| 托盘菜单扩展（开机自启、立即扫描等） | `tray/window.rs::show_menu` 与 `tray::handle_command`；菜单命令 ID 集中定义在 `tray/mod.rs`。 | 新增 `ID_*` 常量、菜单项与 `handle_command` 分支，并复用 `about`/`quit` 的标志位模式通知 UI 线程。 |
| 托盘图标/应用图标替换 | `assets/icon.png` + `tools/make_assets.py` + `build.rs`。 | 替换源图后重新生成 `icon.rgba`/`icon.ico` 并重新构建即可，无需改代码。 |
| 日志保留天数可配置 | `logging::LOG_RETENTION_DAYS` 与 `prune_logs(logs_dir, today, keep_days)` 已参数化。 | 将常量改为 `Config` 字段（带 `#[serde(default)]` 默认 30）并由 `worker`/`DailyLogger` 传入即可，UI 只需新增一个数字输入项。 |
