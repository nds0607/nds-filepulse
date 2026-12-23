# 文件哨兵 FilePulse

纯 Rust 编写的 Windows 桌面工具（egui / eframe）：每隔 N 秒检查指定文件夹或共享目录（含子文件夹），把「今日修改」或「最近 N 分钟内修改」的目标类型文件自动复制到本机目录（可选），并持续记录完整的工作日志。

![界面截图]([demo/gui_release.png](https://private-user-images.githubusercontent.com/372204806/754462782-40b4c97e-dd06-497e-beb6-8b3ad0bdb5ba.png?jwt=eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJpc3MiOiJnaXRodWIuY29tIiwiYXVkIjoicmF3LmdpdGh1YnVzZXJjb250ZW50LmNvbSIsImtleSI6ImtleTUiLCJleHAiOjE3OTc5OTIxNTUsIm5iZiI6MTc5Nzk5MTg1NSwicGF0aCI6Ii8zNzIyMDQ4MDYvNzU0NDYyNzgyLTQwYjRjOTdlLWRkMDYtNDk3ZS1iZWI2LThiM2FkMGJkYjViYS5wbmc_WC1BbXotQWxnb3JpdGhtPUFXUzQtSE1BQy1TSEEyNTYmWC1BbXotQ3JlZGVudGlhbD1BS0lBVkNPRFlMU0E1M1BRSzRaQSUyRjIwMjYxMjIzJTJGdXMtZWFzdC0xJTJGczMlMkZhd3M0X3JlcXVlc3QmWC1BbXotRGF0ZT0yMDI2MTIyM1QwMjEwNTVaJlgtQW16LUV4cGlyZXM9MzAwJlgtQW16LVNpZ25hdHVyZT01MWI2Nzg4N2VhOTQzZDIzYmM3OTM4M2JjYjljNjk0MzhkM2QzMTBkNGE3NzFkNWI3ODIxOGQzZjhlOGFiN2Q3JlgtQW16LVNpZ25lZEhlYWRlcnM9aG9zdCZyZXNwb25zZS1jb250ZW50LXR5cGU9aW1hZ2UlMkZwbmcifQ.ziYPKztZp37bRrVNbTpPMW87qxTXd0d_GFEj_67B3WA))

## 功能一览

- **定时检测**：扫描间隔可设（1–86400 秒），上一轮扫描结束后再计时，不会叠加并发扫描。
- **目标来源**：本地文件夹或 UNC 共享目录（如 `\\nas\share\docs`），递归包含子文件夹，不跟随符号链接。
- **文件类型手动填写**：如 `pdf, docx, xlsx, txt`，也接受 `.pdf`、`*.pdf`、中文逗号/分号/空格分隔；填写 `*` 或留空表示全部类型；大小写不敏感，非法写法会实时提示错误。
- **时间条件（二者为「或」）**：`今日修改`（按本机日历日）与/或 `最新文件：最近 N 分钟内修改`。
- **可选复制到本机目录**：关闭时只检测并记录日志；开启时保留相对目录结构，原文件更新或目标文件缺失会自动重新复制。
- **去重防重复拷贝**：记住每个已处理文件的「修改时间 + 大小」指纹与目标路径，未变化则跳过，不重复占用磁盘和日志。
- **原子复制**：先写入同目录临时文件再重命名覆盖，避免产生半截文件；失败会清理临时文件并记录错误。
- **完整工作日志**：
  - 每条日志记录时间、级别、类型（复制 / 扫描 / 命中 / 异常 / 系统）、耗时（微秒，界面显示为秒）、文件大小、扫描序号、源路径与目标路径、可读描述。
  - 按天分文件追加写入 `logs/YYYY-MM-DD.jsonl`；只保留最近 30 天（含当天），超过保留期的按天日志会在启动与跨日时自动清理并在日志中留下清理说明。
  - 界面右侧汇总「今日已复制、复制总耗时与平均耗时、扫描次数、今日异常」，可筛选、悬停查看详情。
  - 支持导出当日可读文本报告、一键打开日志目录。
- **应用图标与系统托盘**：
  - 同一张牛头图标用于 exe 文件图标（资源管理器/DLL 图标提取）、任务栏/窗口图标、右下角托盘图标以及顶栏软件名左侧的品牌图标。
  - 最小化时窗口直接隐藏到右下角，任务栏不再保留按钮，只显示托盘图标；后台继续按间隔扫描并写日志（隐藏期间不占用界面绘制）。
  - 点击托盘图标弹出菜单：**显示主界面**、**关于**（显示图标、软件名与版本、作者：牛哲、博客：blog.wcld.top，可点击打开博客）、**退出程序**。
  - 托盘菜单「关于」会恢复主界面并弹出关于对话框；按 `Esc` 或点「确定」关闭；点窗口右上角 `×` 退出程序并写入退出日志。
- **中文原生界面**：自动加载系统微软雅黑字体，自绘统一风格控件，高 DPI 感知。

## 构建

环境：Rust 稳定版工具链（本项目在 `rustc 1.100.0`，`stable-x86_64-pc-windows-gnu` 下验证）。依赖已声明在 `Cargo.toml` 中，离线可构建。

Windows（Git Bash）下需要让 `dlltool.exe` 等 GNU 工具可见：

```bash
export PATH="/c/Users/Administrator/.cargo/bin:$PATH"
GNU_BIN="/c/Users/Administrator/.rustup/toolchains/stable-x86_64-pc-windows-gnu/lib/rustlib/x86_64-pc-windows-gnu/bin"
export PATH="$GNU_BIN:$GNU_BIN/self-contained:$PATH"

cargo build --release --offline   # 产物：target/release/filepulse.exe（约 4.5 MB）
cargo test --offline              # 17 项测试
```

发布配置（`Cargo.toml`）：`opt-level = "s"`、`lto = "thin"`、`codegen-units = 1`、`strip = true`；发布版不弹出控制台窗口。

### 图标资源

- 源图：`assets/icon.png`（192×192 RGBA，来自用户提供的图标，透明背景）。
- 派生资源：`assets/icon.rgba`（窗口图标与界面 Logo 纹理用）、`assets/icon.ico`（16/24/32/48/64/128/192 多尺寸，32bpp）。更换图标时重新生成：

```bash
python tools/make_assets.py
```

- `build.rs` 把 `assets/icon.ico` 直接编码为只含 `.rsrc` 段的 COFF 目标文件并链接进 exe（不依赖 `windres` / `rc.exe`），因此资源管理器、任务栏、托盘 `LoadImageW` 读取到的都是同一套图标资源。
- `src/uitest.rs` 仅在 `cargo build --features uitest` 时编译，供无交互桌面环境下用 `FILEPULSE_UITEST_DIR` 输出 egui 帧截图做自动化验收；正式发布构建不启用该特性。

## 运行

```bash
target/release/filepulse.exe                      # 默认数据目录：%LOCALAPPDATA%\FilePulse
target/release/filepulse.exe --data-dir D:\fpdata # 指定数据目录（也可用环境变量 FILEPULSE_DATA_DIR）
```

数据目录优先级：`--data-dir` 参数 > 环境变量 `FILEPULSE_DATA_DIR` > 平台默认 `%LOCALAPPDATA%\FilePulse`。

```
<数据目录>/
├── config.json              用户设置（自动保存）
├── state.json               去重状态（损坏时自动备份为 state.json.bak 并重建）
└── logs/
    └── YYYY-MM-DD.jsonl     按天追加的工作日志
```

### 界面使用

1. **左侧「监控设置」**
   - 目标文件夹 / 共享目录：点「浏览…」选择，或可直接粘贴路径。
   - 本机复制目录（可选）：勾选「复制到本机目录」后生效，不勾选则仅检测记录。
   - 扫描间隔：数字输入，回车或失焦生效。
   - 文件类型（手动填写）：输入时实时显示解析结果（如「当前匹配 4 种类型：docx、pdf、txt、xlsx」）。
   - 时间条件：勾选「今日修改的文件」与/或「最新文件：最近 N 分钟内修改」。
   - 启动程序时自动开始监控：控制启动后是否自动扫描。
   - 修改设置后底部出现「应用并立即扫描 / 放弃更改」按钮；未运行时修改会自动保存。
2. **右上角操作区**
   - 主按钮：开始监控 / 暂停监控（暂停后不再自动扫描，手动「立即扫描」仍可用；去重状态与日志保留）。
   - 「立即扫描」：立刻触发一轮扫描。
   - 状态胶囊与「下次扫描 mm:ss」倒计时。
3. **右侧统计与日志**
   - 四张统计卡：今日已复制、复制总耗时（含平均每次）、扫描次数（含上次用时）、今日异常。
   - 工作日志列表：标签筛选（全部 / 复制 / 扫描 / 异常 / 系统），鼠标悬停某行显示包含源路径、目标路径与耗时的完整详情。
   - 「打开日志目录」「导出今日日志」（弹出保存对话框，默认目录为日志目录，文件名形如 `FilePulse-工作日志-2026-12-21.txt`）。
4. **托盘与最小化**
   - 启动后右下角即出现托盘图标（悬停提示「文件哨兵 FilePulse」）。
   - 点击窗口标题栏的最小化按钮：窗口隐藏到托盘，任务栏不再显示，只保留右下角图标；监控与日志照常运行。
   - 点击托盘图标（左键或右键）弹出菜单：
     - **显示主界面**：恢复并聚焦主窗口；
     - **关于**：恢复主界面并打开「关于」对话框（图标、版本 1.0.0、作者：牛哲、博客：blog.wcld.top，点击博客地址用默认浏览器打开；`Esc` 或「确定」关闭）；
     - **退出程序**：正常关闭窗口，写入「程序退出：监控已停止。」日志并移除托盘图标。
   - 点击窗口右上角 `×` 直接退出程序（与托盘「退出程序」等效）。

## 规则语义

| 规则 | 说明 |
| --- | --- |
| 文件类型 | 仅按扩展名匹配；`path.extension()` 大小写不敏感比较；不含扩展名的文件不匹配任何具体类型，只在 `*` 模式下命中。 |
| 时间条件 | `match_today` 为真时：文件修改时间落在本机当天 00:00–次日 00:00；`match_latest` 为真时：`now - 修改时间 <= N 分钟`（允许小幅未来时间偏差）；任一为真即命中；两者都关则不命中任何文件。 |
| 扫描调度 | 固定延迟：一轮扫描（含复制）完成后才开始计算下一次间隔。 |
| 去重（复制模式） | 指纹（mtime 秒/纳秒 + 大小）相同 且 上次复制成功 且 目标路径一致 且 目标文件仍存在 → 跳过。文件被修改、目标文件被删或目标目录改了都会重新复制。 |
| 去重（仅检测模式） | 指纹相同即跳过，不重复写命中日志。 |
| 复制失败 | 记录「失败」日志（级别 error）并计入今日异常；失败不会被标记为已复制，下一轮扫描会自动重试；目标文件已存在时会被新版覆盖。 |
| 路径安全 | 复制目录不能与源目录相同，也不能位于源目录内部（词法绝对路径预检 + 规范化复核），非法配置不会创建任何目录。 |

## 日志格式

每行一个 JSON 对象（`logs/YYYY-MM-DD.jsonl`）：

```json
{"ts":"2026-12-21T16:47:35.160+08:00","level":"success","kind":"copy","message":"已复制「说明.txt」→ D:\\...\\received3\\说明.txt（12 B，耗时 0.165 秒）","duration_us":164800,"size_bytes":12,"scan_no":1,"source":"...\\source\\说明.txt","destination":"...\\received3\\说明.txt"}
```

字段：`ts`（带时区的本地时间）、`level`（`info` / `success` / `warn` / `error`）、`kind`（`lifecycle` / `scan` / `copy` / `detect`）、`message`（中文可读描述）、`duration_us`（本次操作耗时，微秒）、`size_bytes`（文件大小）、`scan_no`（第几次扫描）、`source`、`destination`（可选）。

- 扫描日志示例：`第 1 次扫描完成：检查 6 个文件，命中 4 个；新变更 4 个（复制 4 个，仅记录 0 个，失败 0 个）；跳过未变化 0 个；本次复制 166 KB，复制耗时 0.518 秒；总用时 0.537 秒`。
- 统计基于当日全部记录计算，界面仅展示最近一部分；损坏的日志行不会导致崩溃，会记入 `skipped_lines` 并在界面提示。

### 日志保留期

- `logs/` 下的按天日志（`YYYY-MM-DD.jsonl`）**自动只保留最近 30 天（含当天）**，更早的文件在以下时机清理：
  - 程序启动时：清理后在当天工作日志中写入一条系统记录「已清理 N 个超过 30 天的历史日志文件（仅保留最近 30 天）。」；
  - 跨日写入新一天日志时：自动执行同样的清理。
- 只删除 `logs/` 顶层严格命名为 `YYYY-MM-DD.jsonl` 的普通文件；该目录中的其他文件、子目录、以及导出到别处的文本报告不会被动到。
- 删除失败（例如文件被占用）不会中断监控，会在清理说明日志中记为警告，并在下次启动或跨日时重试。
- 保留天数集中定义在 `src/logging/retention.rs` 的 `LOG_RETENTION_DAYS`（当前为 30）。

## 测试

```bash
cargo test --offline
```

| 测试文件 | 覆盖内容 |
| --- | --- |
| `tests/rules_tests.rs`（5） | 扩展名解析与非法输入、时间规则边界与「或」语义、配置往返与缺省字段、配置校验与防止自复制、Windows 路径前缀清理 |
| `tests/engine_tests.rs`（6） | 首次扫描复制并保留目录结构与耗时日志、旧文件排除与最新窗口/今日命中、指纹变化重复制与目标缺失恢复、扫描错误记录与恢复、仅检测模式 |
| `tests/logging_tests.rs`（4） | 按天切分/统计/导出完整性、记录详情文本包含时间耗时路径、超过 30 天的按天日志清理（边界日期、幂等、非日志文件与目录不受影响）、首次写入与跨日自动清理 |
| `tests/worker_tests.rs`（2） | 定时扫描/新增文件复制/暂停停止调度、更新配置立即生效并使用新间隔 |

## 已知边界与限制

- 仅支持单个监控源目录与单个目标目录；同一数据目录建议只运行一个实例。
- 共享目录依赖系统已挂载/可访问的 UNC 路径；网络中断时扫描会记录错误并在下一轮自动重试。
- 不做源文件删除同步（源文件被删后目标副本保留）；`state.json` 会随处理过的文件数增长，暂未自动清理。
- 日志按天追加，自动保留最近 30 天（含当天），更早的 `logs/YYYY-MM-DD.jsonl` 在启动与跨日时自动删除；`logs/` 中的其他文件与导出的文本报告不会自动清理。
- 界面字体依赖系统已安装的中文字体（优先微软雅黑 `msyh.ttc`）。
- 托盘图标依赖 Windows 资源管理器任务栏；资源管理器重启后托盘线程会重新注册图标。仅支持 Windows（托盘与 exe 图标资源均为 Win32 实现）。
- 同一时间只应运行一个实例；托盘按窗口标题查找主窗口，多开会互相干扰托盘显示/隐藏。

## 文档

- [docs/architecture.md](docs/architecture.md)：模块划分、数据流、公开接口清单与扩展点
- [docs/ui-guidelines.md](docs/ui-guidelines.md)：界面设计令牌与组件规范
- [docs/verification.md](docs/verification.md)：构建、测试与真机验证记录
