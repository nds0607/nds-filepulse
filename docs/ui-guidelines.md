# 界面规范（UI Guidelines）

本规范约束 `src/ui/*` 的所有界面实现，新增页面/控件须逐项遵守；评审时按第 5 节清单验收。

## 1. 设计令牌（唯一来源：`src/ui/theme.rs`）

禁止在页面代码中硬编码颜色/字体，统一引用常量或 `theme::bold(px)` / `theme::regular(px)`。

| 类别 | 令牌 |
| --- | --- |
| 背景与表面 | `BG`（页面底）、`SURFACE`（卡片）、`SURFACE_ALT`、`ROW_ALT`、`TABLE_HEAD`、`ROW_HOVER`、`SELECTION` |
| 边框 | `BORDER`、`BORDER_STRONG` |
| 文字层级 | `TEXT`（主）、`TEXT_SECONDARY`、`TEXT_MUTED`（辅助/标签）、`TEXT_FAINT`（占位） |
| 主色 | `PRIMARY`、`PRIMARY_HOVER`、`PRIMARY_PRESSED`、`PRIMARY_DISABLED`、`PRIMARY_SOFT`、`PRIMARY_SOFT_BORDER` |
| 语义色 | 成功 `SUCCESS / SUCCESS_TEXT / SUCCESS_SOFT`；异常 `ERROR / ERROR_SOFT / ERROR_BORDER`；警告 `WARN / WARN_SOFT / WARN_BORDER`；耗时 `PURPLE / PURPLE_SOFT` |

## 2. 字体与排版

- 运行时加载系统中文字体（优先 `msyh.ttc`、`msyhbd.ttc`），注册为默认字族与自定义粗体字族 `bold`；缺失中文字体时回退 egui 默认字体。
- 层级：页面标题用 `theme::bold(...)`，字段标签/表头用弱化色，正文用 `TEXT`/`TEXT_SECONDARY`，提示说明用 `TEXT_MUTED` 小号字。
- 长文本必须经 `widgets::fit_text` 按可用宽度二分截断并追加省略号，禁止溢出卡片或撑破列宽；完整内容通过悬停提示（`LogRecord::detail_text()`）查看。
- 数字统计采用等宽对齐的视觉重心（大号粗体数值 + 小号单位）。
- **品牌图标**：顶栏软件名左侧固定 40×40 圆形（`rounding = 20`）显示 `assets/icon.png` 纹理（`app.logo`）；关于对话框用 84×84 圆形（`rounding = 42`）。禁止再用程序化绘制的占位 Logo，窗口图标/托盘图标/顶栏图标必须来自同一源图。

## 3. 布局

- 窗口：默认 1320×860，最小 1120×720；`TopBottomPanel` 顶栏 74px + 1px 分隔线；`CentralPanel` 左右两栏：左栏设置卡片固定宽 416px 独立滚动，右栏自适应。
- 右栏：顶部一行 4 张固定高 108px 的统计卡（间距 12px），下方日志面板占满剩余高度；日志表头固定，数据区 `ScrollArea::show_rows` 虚拟滚动（行高 34px）。
- 间距采用 4 的倍数；卡片内边距一致；不同分组之间用留白或 1px 边框分隔，不叠加多层容器底色。
- 界面每 200ms 请求一次重绘用于倒计时与状态刷新；无变化时不频繁刷新。

## 4. 组件与状态

| 组件 | 约定 |
| --- | --- |
| 按钮 `widgets::button` | 样式枚举 `ButtonStyle::{Primary, Secondary, Chip, ChipActive, Link}`；`Primary` 仅用于顶栏主操作，`Secondary` 用于次要操作（立即扫描、打开目录、导出），`Chip/ChipActive` 用于日志筛选标签，`Link` 用于文字链接。每个按钮都有默认 / 悬停 / 按下 / 禁用 / 焦点 五态，禁用时降低对比度且不响应点击。 |
| 输入框 `cards::text_input` | 统一高度、边框、圆角与内边距；空值显示 `hint_text` 占位；错误由字段下方的语义色提示或顶部告警条承载，不改变输入框尺寸造成抖动。 |
| 数字输入 `cards::drag_u64` | 支持拖拽与键入，带范围约束、单位后缀与最小小数位。 |
| 复选框 `widgets::checkbox` | 自绘方框 + 标签，支持禁用态；标签点击区域等于整行。 |
| 告警条 `widgets::alert_banner` | `AlertKind::{Error, Warning, Success}` 对应语义色底、边框与文案色；`sticky=false` 可自动消失，`sticky=true` 需用户关闭或下次成功操作覆盖。 |
| 统计卡 `cards::stat_card` | 固定宽高：顶部小圆点 + 标题，中部大号数值 + 单位，底部辅助说明一行；数值行用固定高度布局，禁止被子布局撑高。 |
| 日志行 `log_table::draw_row` | 列：时间（`HH:MM:SS`）、类型徽标、耗时（秒/`—`）、工作内容；悬停高亮整行并显示完整详情。 |
| 空状态 `log_table::empty_state` | 无记录/筛选无结果时显示居中说明文案，不留空白表格。 |
| 关于对话框 `ui::about` | 居中 `Window`（标题「关于」、不可缩放/折叠）；内容自上而下：圆形图标 84px、软件名（粗体 19）、`版本 x.y.z`（弱化色）、分隔线、「作者：牛哲」、「博客：blog.wcld.top」（主色 + 下划线 + 手型光标，点击调用系统浏览器）、「确定」主按钮。支持 `Esc` 与标题栏关闭按钮。 |
| 状态可视化 | 顶栏状态胶囊：运行中（绿）、已暂停（灰/黄）、正在扫描/单次扫描中/正在暂停（主色）；进行中的操作必须立即反馈（按钮禁用或文案切换），避免重复触发。 |

## 5. 交付验收清单

1. **令牌合规**：`src/ui/*` 中除 `theme.rs` 外无裸 `Color32::from_rgb` / 硬编码字体；新颜色先加入 `theme.rs`。
2. **布局稳定**：默认与最小窗口尺寸下无横向溢出、无控件重叠、无文字被截断（超长自动省略）；统计卡高度不随内容变化。
3. **状态完整**：主按钮与状态胶囊在所有状态（空闲/运行/暂停/扫描中/暂停中）文案与可用性一致；倒计时仅在运行且非扫描时显示。
4. **交互反馈**：设置修改后有「未应用」提示与「应用并立即扫描 / 放弃更改」，未运行态自动保存；错误用告警条给出可操作原因。
5. **可读与可访问**：正文与背景对比度充足（弱化文字仅用于说明，不用于关键数据）；所有按钮有悬停反馈；交互控件不依赖颜色单独传达状态（同时有文字）。
6. **截图复核**：每次界面改动后截取运行中/暂停/筛选/关于等关键状态，人工核对上述各项；无交互桌面下可用 `cargo build --features uitest` 配合 `FILEPULSE_UITEST_DIR` 输出 egui 帧截图（见 `docs/verification.md`）。
