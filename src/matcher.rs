//! 文件类型过滤与时间匹配规则（纯逻辑，无 IO，便于回归测试）。

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Local};

/// 文件后缀过滤器。留空或包含 `*` 表示全部类型。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtensionFilter {
    All,
    Only(BTreeSet<String>),
}

impl ExtensionFilter {
    /// 解析手动填写的类型：支持 `pdf, docx`、`.pdf`、`*.pdf`、中文逗号/分号/空格分隔。
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut set = BTreeSet::new();
        let separators = |c: char| {
            c == ',' || c == '，' || c == ';' || c == '；' || c.is_whitespace()
        };
        for raw in input.split(separators) {
            let token = raw.trim();
            if token.is_empty() {
                continue;
            }
            if token == "*" {
                return Ok(Self::All);
            }
            let cleaned = token.trim_start_matches('*').trim_start_matches('.').to_lowercase();
            if cleaned.is_empty() || cleaned.contains('.') || cleaned.chars().any(is_invalid_char) {
                return Err(format!(
                    "文件类型「{token}」无效：每项只填一个后缀（如 pdf、docx），不要包含路径或多余通配符。"
                ));
            }
            set.insert(cleaned);
        }
        if set.is_empty() {
            Ok(Self::All)
        } else {
            Ok(Self::Only(set))
        }
    }

    pub fn is_all(&self) -> bool {
        matches!(self, Self::All)
    }

    pub fn count(&self) -> Option<usize> {
        match self {
            Self::All => None,
            Self::Only(set) => Some(set.len()),
        }
    }

    /// 判断文件是否匹配（后缀大小写不敏感）。
    pub fn matches(&self, path: &Path) -> bool {
        match self {
            Self::All => true,
            Self::Only(set) => path
                .extension()
                .and_then(OsStr::to_str)
                .map(|ext| set.contains(&ext.to_lowercase()))
                .unwrap_or(false),
        }
    }

    /// 给界面与日志使用的摘要文本。
    pub fn summary(&self) -> String {
        match self {
            Self::All => "全部类型".to_owned(),
            Self::Only(set) => set.iter().cloned().collect::<Vec<_>>().join("、"),
        }
    }
}

fn is_invalid_char(c: char) -> bool {
    c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}

/// 时间条件：今日修改与/或最近窗口内修改，二者同时勾选时为「或」关系。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeRule {
    pub match_today: bool,
    pub match_latest: bool,
    pub latest_window: Duration,
}

impl TimeRule {
    pub fn new(match_today: bool, match_latest: bool, latest_window: Duration) -> Self {
        Self {
            match_today,
            match_latest,
            latest_window,
        }
    }

    /// `now` 与 `modified` 均使用本地时区；今日按本地日历日判断。
    pub fn matches(&self, now: DateTime<Local>, modified: DateTime<Local>) -> bool {
        let today = self.match_today && modified.date_naive() == now.date_naive();
        let latest = self.match_latest && self.within_latest(now, modified);
        today || latest
    }

    fn within_latest(&self, now: DateTime<Local>, modified: DateTime<Local>) -> bool {
        let window = chrono::Duration::from_std(self.latest_window)
            .unwrap_or_else(|_| chrono::Duration::zero());
        match now.checked_sub_signed(window) {
            Some(cutoff) => modified >= cutoff, // 恰好等于窗口边界、以及时钟偏差导致的未来时间均算「最新」
            None => true,
        }
    }

    pub fn summary(&self) -> String {
        let minutes = self.latest_window.as_secs() / 60;
        match (self.match_today, self.match_latest) {
            (true, true) => format!("今日修改，或最近 {minutes} 分钟内修改"),
            (true, false) => "今日修改".to_owned(),
            (false, true) => format!("最近 {minutes} 分钟内修改（最新）"),
            (false, false) => "未设置时间条件".to_owned(),
        }
    }
}

/// 规范化比较键：Windows 路径大小写不敏感，其余平台保持原样。
pub fn path_key(path: &Path) -> String {
    let text = crate::paths::clean_path(path);
    if cfg!(target_os = "windows") {
        text.to_lowercase()
    } else {
        text
    }
}

/// 相对路径展示文本（统一分隔符为反斜杠，便于阅读）。
pub fn display_relative(relative: &Path) -> String {
    relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("\\")
}

/// 由若干路径片段构造规范化的相对路径（用于测试辅助）。
#[allow(dead_code)]
pub fn join_relative(parts: &[&str]) -> PathBuf {
    parts.iter().collect()
}
