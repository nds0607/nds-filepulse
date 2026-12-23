//! 按天追加的 JSONL 写入器、每日统计与日志加载。

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use super::record::{LogKind, LogLevel, LogRecord};
use super::retention::{prune_logs, LOG_RETENTION_DAYS};

pub fn day_path(logs_dir: &Path, day: NaiveDate) -> PathBuf {
    logs_dir.join(format!("{}.jsonl", day.format("%Y-%m-%d")))
}

/// 逐行追加的按天日志写入器；日期变化时自动切换到新文件。
pub struct DailyLogger {
    logs_dir: PathBuf,
    current_day: Option<NaiveDate>,
    file: Option<File>,
}

impl DailyLogger {
    pub fn new(logs_dir: PathBuf) -> Self {
        Self { logs_dir, current_day: None, file: None }
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    pub fn append(&mut self, record: &LogRecord) -> io::Result<()> {
        let day = record.ts.date_naive();
        if self.current_day != Some(day) || self.file.is_none() {
            fs::create_dir_all(&self.logs_dir)?;
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(day_path(&self.logs_dir, day))?;
            self.current_day = Some(day);
            self.file = Some(file);
            // 首次写入或跨日新建文件时顺手清理超过保留期的历史日志；清理失败不影响写日志。
            let _ = prune_logs(&self.logs_dir, day, LOG_RETENTION_DAYS);
        }
        let line = serde_json::to_string(record).map_err(io::Error::other)?;
        let file = self.file.as_mut().expect("日志文件已在上方打开");
        file.write_all(line.as_bytes())?;
        file.write_all(b"\n")?;
        file.flush()
    }
}

/// 某日统计，可随实时日志增量更新；只统计成功复制、扫描、异常与仅命中记录。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DailyStats {
    pub copies: u64,
    pub copied_bytes: u64,
    pub copied_us: u64,
    pub scans: u64,
    pub errors: u64,
    pub detected: u64,
}

impl DailyStats {
    pub fn add(&mut self, record: &LogRecord) {
        if record.kind == LogKind::Scan {
            self.scans += 1;
        }
        if record.level == LogLevel::Error {
            self.errors += 1;
        }
        if record.kind == LogKind::Detect {
            self.detected += 1;
        }
        if record.kind == LogKind::Copy && record.level == LogLevel::Success {
            self.copies += 1;
            self.copied_bytes = self
                .copied_bytes
                .saturating_add(record.size_bytes.unwrap_or(0));
            self.copied_us = self
                .copied_us
                .saturating_add(record.duration_us.unwrap_or(0));
        }
    }

    pub fn avg_copy_us(&self) -> u64 {
        if self.copies == 0 {
            0
        } else {
            self.copied_us / self.copies
        }
    }
}

/// 某天日志的加载结果：`records` 受 `limit` 限制（保留最近的），统计始终基于全部记录。
#[derive(Debug)]
pub struct DayView {
    pub records: Vec<LogRecord>,
    pub stats: DailyStats,
    pub total_records: usize,
    pub skipped_lines: usize,
    pub read_error: Option<String>,
}

pub fn load_day(logs_dir: &Path, day: NaiveDate, limit: Option<usize>) -> DayView {
    let path = day_path(logs_dir, day);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => {
            return DayView {
                records: Vec::new(),
                stats: DailyStats::default(),
                total_records: 0,
                skipped_lines: 0,
                read_error: Some(format!("读取日志文件失败：{err}")),
            };
        }
    };
    let mut records = Vec::new();
    let mut stats = DailyStats::default();
    let mut total_records = 0usize;
    let mut skipped_lines = 0usize;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<LogRecord>(line) {
            Ok(record) => {
                total_records += 1;
                stats.add(&record);
                records.push(record);
            }
            Err(_) => skipped_lines += 1,
        }
    }
    if let Some(limit) = limit {
        if records.len() > limit {
            let drop_count = records.len() - limit;
            records.drain(..drop_count);
        }
    }
    DayView { records, stats, total_records, skipped_lines, read_error: None }
}
