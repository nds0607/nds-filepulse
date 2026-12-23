//! 历史日志清理：只保留最近 [`LOG_RETENTION_DAYS`] 天（含当天）的按天日志文件。

use std::fs;
use std::io;
use std::path::Path;

use chrono::NaiveDate;

use super::record::{LogKind, LogLevel, LogRecord};

/// 按天日志文件的保留天数（含当天）。更早的 `YYYY-MM-DD.jsonl` 会被自动清理。
pub const LOG_RETENTION_DAYS: i64 = 30;

/// 一次清理的结果：已删除的日志日期与删除失败项（文件名、原因）。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub removed: Vec<NaiveDate>,
    pub failed: Vec<(String, String)>,
}

impl PruneReport {
    pub fn removed_count(&self) -> usize {
        self.removed.len()
    }

    /// 清理产生了删除或失败时返回一条可写入工作日志的说明；无变化时返回 `None`。
    pub fn to_notice(&self) -> Option<LogRecord> {
        if !self.failed.is_empty() {
            let detail = self
                .failed
                .iter()
                .map(|(name, err)| format!("{name}（{err}）"))
                .collect::<Vec<_>>()
                .join("；");
            return Some(LogRecord::new(
                LogLevel::Warn,
                LogKind::Lifecycle,
                format!(
                    "历史日志清理未完成：已删除 {} 个，{} 个删除失败：{detail}。",
                    self.removed.len(),
                    self.failed.len()
                ),
            ));
        }
        if self.removed.is_empty() {
            return None;
        }
        Some(LogRecord::new(
            LogLevel::Info,
            LogKind::Lifecycle,
            format!(
                "已清理 {} 个超过 {LOG_RETENTION_DAYS} 天的历史日志文件（仅保留最近 {LOG_RETENTION_DAYS} 天）。",
                self.removed.len()
            ),
        ))
    }
}

/// 保留 `today` 及之前 `keep_days - 1` 天的日志，删除更早的按天日志文件。
///
/// 只处理 `logs_dir` 顶层严格命名为 `YYYY-MM-DD.jsonl` 的普通文件；其他文件、子目录与符号链接不受影响。
/// 清理失败不会中断调用方，失败项记录在返回值中。
pub fn prune_logs(logs_dir: &Path, today: NaiveDate, keep_days: i64) -> PruneReport {
    let mut report = PruneReport::default();
    let keep_days = keep_days.max(1);
    let Some(cutoff) = today.checked_sub_signed(chrono::Duration::days(keep_days - 1)) else {
        return report;
    };
    let entries = match fs::read_dir(logs_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return report,
        Err(err) => {
            report
                .failed
                .push((logs_dir.display().to_string(), err.to_string()));
            return report;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                report
                    .failed
                    .push((logs_dir.display().to_string(), err.to_string()));
                continue;
            }
        };
        let name = entry.file_name();
        let Some(day) = parse_day_file_name(&name.to_string_lossy()) else {
            continue;
        };
        if day >= cutoff {
            continue;
        }
        let path = entry.path();
        // 只清理普通文件；目录与符号链接一律跳过，避免误删。
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_file() => {}
            _ => continue,
        }
        match fs::remove_file(&path) {
            Ok(()) => report.removed.push(day),
            Err(err) => report
                .failed
                .push((name.to_string_lossy().into_owned(), err.to_string())),
        }
    }
    report.removed.sort_unstable();
    report
}

/// 解析 `YYYY-MM-DD.jsonl` 文件名为日期；不符合严格格式时返回 `None`。
fn parse_day_file_name(name: &str) -> Option<NaiveDate> {
    let date = name.strip_suffix(".jsonl")?;
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()
}
