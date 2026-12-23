//! 配置模型：持久化、语法校验与运行期路径解析。

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::matcher::{path_key, ExtensionFilter, TimeRule};
use crate::paths::{atomic_write, default_destination};

pub const MIN_INTERVAL_SECS: u64 = 1;
pub const MAX_INTERVAL_SECS: u64 = 86_400;
pub const MIN_LATEST_MINUTES: u64 = 1;
pub const MAX_LATEST_MINUTES: u64 = 525_600;

/// 用户可编辑的完整设置。字段缺省时使用默认值，保证旧配置可平滑升级。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Config {
    pub source_dir: String,
    pub dest_dir: String,
    pub copy_enabled: bool,
    pub interval_secs: u64,
    pub extensions: String,
    pub match_today: bool,
    pub match_latest: bool,
    pub latest_minutes: u64,
    /// 启动时若设置有效则自动开始监控。
    pub auto_start: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            source_dir: String::new(),
            dest_dir: default_destination(),
            copy_enabled: true,
            interval_secs: 10,
            extensions: "pdf, docx, xlsx, xls, csv, txt, png, jpg, jpeg".to_owned(),
            match_today: true,
            match_latest: true,
            latest_minutes: 60,
            auto_start: true,
        }
    }
}

impl Config {
    /// 读取配置；文件不存在返回 `Ok(None)`，损坏返回可展示的错误。
    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Self>(&text)
                .map(Some)
                .map_err(|e| format!("配置文件格式错误：{e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("读取配置文件失败：{e}")),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        atomic_write(path, text.as_bytes())
    }

    pub fn time_rule(&self) -> TimeRule {
        TimeRule::new(
            self.match_today,
            self.match_latest,
            Duration::from_secs(self.latest_minutes.saturating_mul(60)),
        )
    }

    pub fn extension_filter(&self) -> Result<ExtensionFilter, String> {
        ExtensionFilter::parse(&self.extensions)
    }

    pub fn extension_summary(&self) -> String {
        self.extension_filter()
            .map(|f| f.summary())
            .unwrap_or_else(|_| "（类型填写有误）".to_owned())
    }

    pub fn rule_summary(&self) -> String {
        self.time_rule().summary()
    }

    pub fn destination_summary(&self) -> String {
        if self.copy_enabled {
            format!("复制到「{}」", self.dest_dir.trim())
        } else {
            "未启用复制（仅检测并记录日志）".to_owned()
        }
    }

    /// 只做不触碰文件系统的语法检查，供界面实时提示与草稿自动保存使用。
    pub fn validate_syntax(&self) -> Result<(), String> {
        if self.source_dir.trim().is_empty() {
            return Err("请先选择目标文件夹或共享目录。".to_owned());
        }
        if !(MIN_INTERVAL_SECS..=MAX_INTERVAL_SECS).contains(&self.interval_secs) {
            return Err(format!(
                "扫描间隔需在 {MIN_INTERVAL_SECS}–{MAX_INTERVAL_SECS} 秒之间。"
            ));
        }
        if !self.match_today && !self.match_latest {
            return Err("请至少勾选一个时间条件：今日修改，或最近 N 分钟内修改。".to_owned());
        }
        if !(MIN_LATEST_MINUTES..=MAX_LATEST_MINUTES).contains(&self.latest_minutes) {
            return Err(format!(
                "最新文件的分钟数需在 {MIN_LATEST_MINUTES}–{MAX_LATEST_MINUTES} 之间。"
            ));
        }
        ExtensionFilter::parse(&self.extensions)?;
        if self.copy_enabled && self.dest_dir.trim().is_empty() {
            return Err("已启用「复制到本机目录」，请选择本机复制目录。".to_owned());
        }
        Ok(())
    }

    /// 运行期解析：规范化真实路径、按需创建本机复制目录、阻止复制目录落在目标目录内部。
    pub fn resolve(&self) -> Result<ResolvedConfig, String> {
        self.validate_syntax()?;
        let source_raw = Path::new(self.source_dir.trim());
        let source_abs = absolute_lexical(source_raw)
            .map_err(|e| format!("无法解析目标目录 {}：{e}", source_raw.display()))?;
        let source_root = fs::canonicalize(source_raw)
            .map_err(|e| format!("目标目录无法访问：{}（{e}）", source_raw.display()))?;
        if !source_root.is_dir() {
            return Err(format!("目标路径不是文件夹：{}", source_raw.display()));
        }
        let dest_root = if self.copy_enabled {
            let dest_raw = Path::new(self.dest_dir.trim());
            // 先做词法级包含检查（同时比对用户写法的绝对路径与规范路径，兼容 8.3 短路径），
            // 避免在拒绝「复制目录位于目标目录内部」之前就先创建了目录。
            let dest_abs = absolute_lexical(dest_raw)
                .map_err(|e| format!("无法解析本机复制目录 {}：{e}", dest_raw.display()))?;
            if is_same_or_inside(&dest_abs, &source_abs) || is_same_or_inside(&dest_abs, &source_root) {
                return Err(COPY_DIR_INSIDE_SOURCE.to_owned());
            }
            fs::create_dir_all(dest_raw)
                .map_err(|e| format!("无法创建本机复制目录 {}：{e}", dest_raw.display()))?;
            let dest_root = fs::canonicalize(dest_raw)
                .map_err(|e| format!("本机复制目录无法访问：{}（{e}）", dest_raw.display()))?;
            // 规范路径复核（覆盖经由符号链接、目录联接或 `..` 绕回目标目录内部的情况）。
            if is_same_or_inside(&dest_root, &source_root) {
                return Err(COPY_DIR_INSIDE_SOURCE.to_owned());
            }
            Some(dest_root)
        } else {
            None
        };
        Ok(ResolvedConfig {
            source_root,
            dest_root,
            filter: ExtensionFilter::parse(&self.extensions)?,
            time_rule: self.time_rule(),
            interval: Duration::from_secs(self.interval_secs),
        })
    }
}

const COPY_DIR_INSIDE_SOURCE: &str =
    "本机复制目录不能与目标目录相同，也不能位于目标目录内部，否则会重复复制。";

/// 将路径转为绝对路径并做词法规范化（处理 `.` 与 `..`），不访问磁盘。
fn absolute_lexical(path: &Path) -> std::io::Result<PathBuf> {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    Ok(normalized)
}

/// 判断 `child` 是否等于 `parent` 或位于其内部（Windows 下大小写不敏感）。
fn is_same_or_inside(child: &Path, parent: &Path) -> bool {
    let child_key = path_key(child);
    let parent_key = path_key(parent);
    Path::new(&child_key).starts_with(Path::new(&parent_key))
}

/// 校验并解析后的运行期配置，供引擎与调度器使用。
#[derive(Clone, Debug)]
pub struct ResolvedConfig {
    pub source_root: PathBuf,
    /// `None` 表示未启用复制，仅检测并记录日志。
    pub dest_root: Option<PathBuf>,
    pub filter: ExtensionFilter,
    pub time_rule: TimeRule,
    pub interval: Duration,
}
