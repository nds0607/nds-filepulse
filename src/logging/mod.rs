//! 工作日志的公共模型。
//!
//! - [`record`]：日志级别、类别与单条记录；
//! - [`logger`]：按天追加的 JSONL 写入器、每日统计与加载；
//! - [`report`]：可读文本导出与大小/耗时格式化；
//! - [`retention`]：历史按天日志的保留期清理。

mod logger;
mod record;
mod report;
mod retention;

pub use logger::{day_path, load_day, DailyLogger, DailyStats, DayView};
pub use record::{LogKind, LogLevel, LogRecord};
pub use report::{export_day_text, format_secs, format_size, render_day_text};
pub use retention::{prune_logs, PruneReport, LOG_RETENTION_DAYS};
