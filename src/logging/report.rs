//! 可读文本导出与文件大小 / 耗时格式化。

use std::fs;
use std::path::Path;

use chrono::{Local, NaiveDate};

use super::logger::{load_day, DayView};

/// 将某天完整日志（不受界面展示条数限制）导出为可读文本文件。
pub fn export_day_text(logs_dir: &Path, day: NaiveDate, dest: &Path) -> Result<DayView, String> {
    let view = load_day(logs_dir, day, None);
    if let Some(err) = &view.read_error {
        return Err(err.clone());
    }
    let text = render_day_text(day, &view);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败：{e}"))?;
    }
    fs::write(dest, text.as_bytes()).map_err(|e| format!("写入导出文件失败：{e}"))?;
    Ok(view)
}

pub fn render_day_text(day: NaiveDate, view: &DayView) -> String {
    let mut text = String::new();
    text.push_str("文件哨兵 FilePulse · 工作日志\n");
    text.push_str(&format!("日期：{}\n", day.format("%Y-%m-%d")));
    text.push_str(&format!(
        "导出时间：{}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S")
    ));
    text.push_str(&format!(
        "今日复制：{} 个文件（{}），复制总耗时 {} 秒，平均每次 {} 秒\n",
        view.stats.copies,
        format_size(view.stats.copied_bytes),
        format_secs(view.stats.copied_us),
        format_secs(view.stats.avg_copy_us())
    ));
    text.push_str(&format!(
        "扫描次数：{} 次；仅命中未复制：{} 条；异常：{} 条；日志总数：{} 条\n",
        view.stats.scans, view.stats.detected, view.stats.errors, view.total_records
    ));
    if view.skipped_lines > 0 {
        text.push_str(&format!(
            "提示：日志文件中有 {} 行损坏记录，已在统计与导出中忽略。\n",
            view.skipped_lines
        ));
    }
    text.push_str("----------------------------------------------------------------\n");
    for record in &view.records {
        text.push_str(&format!(
            "[{}] [{}] [{}] {}\n",
            record.ts.format("%Y-%m-%d %H:%M:%S"),
            record.kind.label(),
            record.level.label(),
            record.message
        ));
    }
    text
}

/// 人类可读的文件大小（1024 进制）。
pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB", "PB"];
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", units[unit])
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

/// 微秒耗时格式化为秒，保留 3 位小数（例如 0.003）。
pub fn format_secs(duration_us: u64) -> String {
    format!("{:.3}", duration_us as f64 / 1_000_000.0)
}
