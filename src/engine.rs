//! 扫描引擎：一次扫描 = 解析配置 → 枚举过滤 → 去重复制/记录 → 保存状态 → 生成日志。
//!
//! 引擎不依赖界面与线程调度，可直接在测试中调用；后台线程由 [`crate::worker`] 驱动。

use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use chrono::Local;

use crate::config::Config;
use crate::fsops;
use crate::logging::{format_secs, format_size, DailyLogger, LogKind, LogLevel, LogRecord};
use crate::matcher::{display_relative, path_key};
use crate::paths::clean_path;
use crate::state::CopyState;

/// 一次扫描的统计摘要，用于日志消息与界面「上次扫描」展示。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanSummary {
    pub scan_no: u64,
    pub total_files: usize,
    pub matched_files: usize,
    pub new_or_changed: usize,
    pub copied_files: usize,
    pub detected_files: usize,
    pub skipped_files: usize,
    pub failed_files: usize,
    pub warnings: usize,
    pub duration_us: u64,
    pub copy_time_us: u64,
    pub copied_bytes: u64,
    pub error: Option<String>,
}

/// 一次扫描的完整产物：结构化摘要 + 待写入/推送给界面的日志（按发生顺序，摘要日志在最后）。
#[derive(Debug)]
pub struct ScanOutcome {
    pub summary: ScanSummary,
    pub records: Vec<LogRecord>,
}

pub struct Engine {
    state: CopyState,
    state_path: PathBuf,
    logger: DailyLogger,
    scan_seq: u64,
}

impl Engine {
    /// 创建引擎并加载去重状态；状态文件损坏时会备份旧文件并生成一条警告日志。
    pub fn new(state_path: PathBuf, logs_dir: PathBuf) -> (Self, Vec<LogRecord>) {
        let mut records = Vec::new();
        let state = match CopyState::load(&state_path) {
            Ok(Some(state)) => state,
            Ok(None) => CopyState::default(),
            Err(err) => {
                let backup = state_path.with_extension("json.bak");
                let backup_note = match fs::rename(&state_path, &backup) {
                    Ok(()) => format!("旧文件已备份为 {}", clean_path(&backup)),
                    Err(e) => format!("备份旧文件失败：{e}"),
                };
                records.push(LogRecord::new(
                    LogLevel::Warn,
                    LogKind::Lifecycle,
                    format!(
                        "状态文件损坏或无法读取（{err}），已重新建立复制去重记录；{backup_note}。此前已复制的未变化文件会重新归档一次。"
                    ),
                ));
                CopyState::default()
            }
        };
        let engine = Self {
            state,
            state_path,
            logger: DailyLogger::new(logs_dir),
            scan_seq: 0,
        };
        (engine, records)
    }

    pub fn logger_mut(&mut self) -> &mut DailyLogger {
        &mut self.logger
    }

    pub fn scan_seq(&self) -> u64 {
        self.scan_seq
    }

    /// 执行一次完整扫描。配置无效或目录不可访问时不会中断监控，而是返回带错误摘要的日志。
    pub fn scan(&mut self, cfg: &Config) -> ScanOutcome {
        let started = Instant::now();
        self.scan_seq += 1;
        let scan_no = self.scan_seq;
        let mut records = Vec::new();
        let resolved = match cfg.resolve() {
            Ok(resolved) => resolved,
            Err(err) => {
                let duration_us = elapsed_us(started);
                records.push(
                    LogRecord::new(
                        LogLevel::Error,
                        LogKind::Scan,
                        format!("第 {scan_no} 次扫描中止：{err}"),
                    )
                    .scan_no(scan_no)
                    .duration_us(duration_us),
                );
                return ScanOutcome {
                    summary: ScanSummary {
                        scan_no,
                        duration_us,
                        error: Some(err),
                        ..Default::default()
                    },
                    records,
                };
            }
        };

        let now = Local::now();
        let collected = fsops::collect_files(
            &resolved.source_root,
            &resolved.filter,
            &resolved.time_rule,
            now,
        );
        let mut summary = ScanSummary {
            scan_no,
            total_files: collected.total_files,
            matched_files: collected.files.len(),
            warnings: collected.warnings.len(),
            ..Default::default()
        };
        for warning in collected.warnings.iter().take(20) {
            records.push(
                LogRecord::new(LogLevel::Warn, LogKind::Scan, format!("扫描提示：{warning}"))
                    .scan_no(scan_no),
            );
        }
        if summary.warnings > 20 {
            records.push(
                LogRecord::new(
                    LogLevel::Warn,
                    LogKind::Scan,
                    format!("另有 {} 条目录读取提示未逐条记录。", summary.warnings - 20),
                )
                .scan_no(scan_no),
            );
        }

        let mut dirty = false;
        for file in &collected.files {
            let source_key = path_key(&file.path);
            let rel_text = display_relative(&file.relative);
            if let Some(dest_root) = &resolved.dest_root {
                let dest_abs = dest_root.join(&file.relative);
                let dest_disp = clean_path(&dest_abs);
                if self.state.should_skip(&source_key, file.sig, Some(&dest_disp)) {
                    summary.skipped_files += 1;
                    continue;
                }
                summary.new_or_changed += 1;
                match fsops::copy_atomic(&file.path, &dest_abs) {
                    Ok(done) => {
                        summary.copied_files += 1;
                        summary.copied_bytes = summary.copied_bytes.saturating_add(done.bytes);
                        summary.copy_time_us = summary.copy_time_us.saturating_add(done.duration_us);
                        records.push(
                            LogRecord::new(
                                LogLevel::Success,
                                LogKind::Copy,
                                format!(
                                    "已复制「{rel_text}」→ {}（{}，耗时 {} 秒）",
                                    dest_disp,
                                    format_size(done.bytes),
                                    format_secs(done.duration_us)
                                ),
                            )
                            .scan_no(scan_no)
                            .duration_us(done.duration_us)
                            .size_bytes(done.bytes)
                            .source(clean_path(&file.path))
                            .destination(dest_disp.clone()),
                        );
                        self.state.mark_copied(source_key, file.sig, dest_disp);
                        dirty = true;
                    }
                    Err(fail) => {
                        summary.failed_files += 1;
                        records.push(
                            LogRecord::new(
                                LogLevel::Error,
                                LogKind::Copy,
                                format!(
                                    "复制失败「{rel_text}」→ {dest_disp}：{}（已耗时 {} 秒）",
                                    fail.error,
                                    format_secs(fail.duration_us)
                                ),
                            )
                            .scan_no(scan_no)
                            .duration_us(fail.duration_us)
                            .size_bytes(file.sig.size)
                            .source(clean_path(&file.path))
                            .destination(dest_disp),
                        );
                    }
                }
            } else {
                if self.state.should_skip(&source_key, file.sig, None) {
                    summary.skipped_files += 1;
                    continue;
                }
                summary.new_or_changed += 1;
                summary.detected_files += 1;
                records.push(
                    LogRecord::new(
                        LogLevel::Info,
                        LogKind::Detect,
                        format!(
                            "命中文件（未启用复制）「{rel_text}」：修改于 {}，大小 {}；源路径 {}",
                            file.modified.format("%Y-%m-%d %H:%M:%S"),
                            format_size(file.sig.size),
                            clean_path(&file.path)
                        ),
                    )
                    .scan_no(scan_no)
                    .size_bytes(file.sig.size)
                    .source(clean_path(&file.path)),
                );
                self.state.mark_detected(source_key, file.sig);
                dirty = true;
            }
        }

        let mut state_save_failed = false;
        if dirty {
            if let Err(err) = self.state.save(&self.state_path) {
                state_save_failed = true;
                records.push(
                    LogRecord::new(
                        LogLevel::Error,
                        LogKind::Scan,
                        format!(
                            "保存复制去重状态失败：{err}；已处理文件可能在下次扫描时被重复复制。"
                        ),
                    )
                    .scan_no(scan_no),
                );
            }
        }

        summary.duration_us = elapsed_us(started);
        let level = if summary.failed_files > 0 || summary.warnings > 0 || state_save_failed {
            LogLevel::Warn
        } else {
            LogLevel::Info
        };
        let message = summary_message(&summary);
        records.push(
            LogRecord::new(level, LogKind::Scan, message)
                .scan_no(scan_no)
                .duration_us(summary.duration_us),
        );
        ScanOutcome { summary, records }
    }
}

fn summary_message(summary: &ScanSummary) -> String {
    format!(
        "第 {} 次扫描完成：检查 {} 个文件，命中 {} 个；新变更 {} 个（复制 {} 个，仅记录 {} 个，失败 {} 个）；跳过未变化 {} 个；本次复制 {}，复制耗时 {} 秒；总用时 {} 秒",
        summary.scan_no,
        summary.total_files,
        summary.matched_files,
        summary.new_or_changed,
        summary.copied_files,
        summary.detected_files,
        summary.failed_files,
        summary.skipped_files,
        format_size(summary.copied_bytes),
        format_secs(summary.copy_time_us),
        format_secs(summary.duration_us),
    )
}

fn elapsed_us(started: Instant) -> u64 {
    started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64
}
