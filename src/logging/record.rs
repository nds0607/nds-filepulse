//! 日志级别、类别与单条日志记录（JSONL 中的一行）。

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use super::report::format_secs;
use super::format_size;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    Info,
    Success,
    Warn,
    Error,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Info => "信息",
            Self::Success => "成功",
            Self::Warn => "警告",
            Self::Error => "错误",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogKind {
    /// 监控生命周期：开始、暂停、设置更新、程序退出、状态恢复。
    Lifecycle,
    /// 一次扫描的摘要或中止原因。
    Scan,
    /// 单个文件的复制成功 / 失败。
    Copy,
    /// 未启用复制时的命中记录。
    Detect,
}

impl LogKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lifecycle => "系统",
            Self::Scan => "扫描",
            Self::Copy => "复制",
            Self::Detect => "命中",
        }
    }
}

/// 一条工作日志。JSONL 中每行一个对象，只追加不修改。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogRecord {
    pub ts: DateTime<Local>,
    pub level: LogLevel,
    pub kind: LogKind,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_no: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
}

impl LogRecord {
    pub fn new(level: LogLevel, kind: LogKind, message: impl Into<String>) -> Self {
        Self::at(Local::now(), level, kind, message)
    }

    pub fn at(
        ts: DateTime<Local>,
        level: LogLevel,
        kind: LogKind,
        message: impl Into<String>,
    ) -> Self {
        Self {
            ts,
            level,
            kind,
            message: message.into(),
            duration_us: None,
            size_bytes: None,
            scan_no: None,
            source: None,
            destination: None,
        }
    }

    pub fn duration_us(mut self, duration_us: u64) -> Self {
        self.duration_us = Some(duration_us);
        self
    }

    pub fn size_bytes(mut self, size_bytes: u64) -> Self {
        self.size_bytes = Some(size_bytes);
        self
    }

    pub fn scan_no(mut self, scan_no: u64) -> Self {
        self.scan_no = Some(scan_no);
        self
    }

    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    pub fn destination(mut self, destination: impl Into<String>) -> Self {
        self.destination = Some(destination.into());
        self
    }

    pub fn time_text(&self) -> String {
        self.ts.format("%H:%M:%S").to_string()
    }

    /// 悬停提示用的完整信息。
    pub fn detail_text(&self) -> String {
        let mut lines = vec![
            format!("时间：{}", self.ts.format("%Y-%m-%d %H:%M:%S")),
            format!("类型：{} · 级别：{}", self.kind.label(), self.level.label()),
        ];
        if let Some(us) = self.duration_us {
            lines.push(format!("耗时：{} 秒", format_secs(us)));
        }
        if let Some(bytes) = self.size_bytes {
            lines.push(format!("大小：{}（{bytes} 字节）", format_size(bytes)));
        }
        lines.push(self.message.clone());
        if let Some(src) = &self.source {
            lines.push(format!("源路径：{src}"));
        }
        if let Some(dst) = &self.destination {
            lines.push(format!("目标路径：{dst}"));
        }
        lines.join("\n")
    }
}
