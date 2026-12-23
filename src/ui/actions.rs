//! 界面动作与后台事件处理：开始/暂停/应用设置/立即扫描/导出日志/日志状态维护。

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Local, NaiveDate};
use filepulse::logging::{self, load_day, LogKind, LogLevel, LogRecord};
use filepulse::paths::open_in_explorer;
use filepulse::worker::{Command, WorkerEvent, WorkerStatus};

use super::app::{FilePulseApp, AUTOSAVE_DELAY, MAX_UI_LOGS};
use super::widgets::AlertKind;

impl FilePulseApp {
    pub(crate) fn dirty_running(&self) -> bool {
        self.status.running
            && self
                .running_config
                .as_ref()
                .is_some_and(|active| active != &self.form)
    }

    pub(crate) fn save_form(&mut self) -> Result<(), String> {
        self.form
            .save(&self.paths.config_file())
            .map_err(|err| format!("保存设置失败：{err}"))?;
        self.saved_config = self.form.clone();
        Ok(())
    }

    pub(crate) fn set_alert(&mut self, kind: AlertKind, text: impl Into<String>, sticky: bool) {
        self.alert = Some(super::widgets::Alert::new(kind, text, sticky));
    }

    fn resolve_form(&mut self) -> bool {
        match self.form.resolve().map(|_| ()) {
            Ok(()) => true,
            Err(err) => {
                self.set_alert(AlertKind::Error, err, false);
                false
            }
        }
    }

    pub(crate) fn begin_start(&mut self) {
        if !self.worker.send(Command::Start(self.form.clone())) {
            self.set_alert(AlertKind::Error, "后台监控线程不可用，请重启程序。", true);
            return;
        }
        self.running_config = Some(self.form.clone());
        self.pause_requested = false;
        self.status.running = true;
        self.status.scanning = true;
        self.status.next_scan_epoch_ms = None;
        self.alert = None;
        self.last_edit_at = None;
    }

    /// 页头主按钮：停止时「开始监控」，运行时「暂停监控」。
    pub(crate) fn on_primary(&mut self) {
        if self.pause_requested {
            return;
        }
        if self.status.running {
            if self.worker.send(Command::Pause) {
                self.pause_requested = true;
                self.alert = None;
            } else {
                self.set_alert(AlertKind::Error, "后台监控线程不可用，请重启程序。", true);
            }
            return;
        }
        if self.status.scanning || !self.resolve_form() {
            return;
        }
        if let Err(err) = self.save_form() {
            self.set_alert(AlertKind::Error, err, true);
            return;
        }
        self.begin_start();
    }

    /// 运行中应用修改后的设置（立即扫描并重置倒计时）。
    pub(crate) fn on_apply(&mut self) {
        if !self.status.running || self.pause_requested || !self.resolve_form() {
            return;
        }
        if let Err(err) = self.save_form() {
            self.set_alert(AlertKind::Error, err, true);
            return;
        }
        if !self.worker.send(Command::Update(self.form.clone())) {
            self.set_alert(AlertKind::Error, "后台监控线程不可用，请重启程序。", true);
            return;
        }
        self.running_config = Some(self.form.clone());
        self.status.scanning = true;
        self.status.next_scan_epoch_ms = None;
        self.alert = None;
        self.last_edit_at = None;
    }

    pub(crate) fn on_discard(&mut self) {
        if let Some(active) = &self.running_config {
            self.form = active.clone();
            self.alert = None;
            self.last_edit_at = None;
        }
    }

    /// 「立即扫描」：运行中且有未应用修改时先应用；暂停状态下执行一次不影响运行状态的扫描。
    pub(crate) fn on_scan_now(&mut self) {
        if self.status.scanning || self.pause_requested {
            return;
        }
        if self.status.running {
            if self.dirty_running() {
                self.on_apply();
                return;
            }
            let Some(cfg) = self.running_config.clone() else {
                return;
            };
            if !self.worker.send(Command::ScanNow(cfg)) {
                self.set_alert(AlertKind::Error, "后台监控线程不可用，请重启程序。", true);
                return;
            }
        } else {
            if !self.resolve_form() {
                return;
            }
            if let Err(err) = self.save_form() {
                self.set_alert(AlertKind::Error, err, true);
                return;
            }
            if !self.worker.send(Command::ScanNow(self.form.clone())) {
                self.set_alert(AlertKind::Error, "后台监控线程不可用，请重启程序。", true);
                return;
            }
            self.last_edit_at = None;
        }
        self.status.scanning = true;
        self.status.next_scan_epoch_ms = None;
        self.alert = None;
    }

    pub(crate) fn export_today(&mut self) {
        let day = self.view_day;
        let logs_dir = self.paths.logs_dir();
        let default_name = format!("FilePulse-工作日志-{}.txt", day.format("%Y-%m-%d"));
        let picked = rfd::FileDialog::new()
            .set_title("导出今日工作日志")
            .add_filter("文本文件", &["txt"])
            .set_directory(&logs_dir)
            .set_file_name(&default_name)
            .save_file();
        let Some(path) = picked else { return };
        match logging::export_day_text(&logs_dir, day, &path) {
            Ok(view) => self.set_alert(
                AlertKind::Success,
                format!(
                    "已导出今日日志（共 {} 条记录）到 {}",
                    view.total_records,
                    path.display()
                ),
                true,
            ),
            Err(err) => self.set_alert(AlertKind::Error, format!("导出日志失败：{err}"), true),
        }
    }

    pub(crate) fn open_logs_dir(&mut self) {
        let dir = self.paths.logs_dir();
        if let Err(err) = std::fs::create_dir_all(&dir).and_then(|_| open_in_explorer(&dir)) {
            self.set_alert(AlertKind::Error, format!("无法打开日志目录：{err}"), true);
        }
    }

    /// 格式化下次扫描倒计时（运行中且未在扫描 / 暂停时）。
    pub(crate) fn countdown_text(&self) -> Option<String> {
        if !self.status.running || self.status.scanning || self.pause_requested {
            return None;
        }
        let target = self.status.next_scan_epoch_ms?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let secs = target.saturating_sub(now).div_ceil(1000);
        let hours = secs / 3600;
        let minutes = (secs % 3600) / 60;
        let seconds = secs % 60;
        Some(if hours > 0 {
            format!("{hours:02}:{minutes:02}:{seconds:02}")
        } else {
            format!("{minutes:02}:{seconds:02}")
        })
    }

    pub(crate) fn record_passes_filter(&self, record: &LogRecord) -> bool {
        match self.filter {
            super::app::LogFilter::All => true,
            super::app::LogFilter::Copy => record.kind == LogKind::Copy,
            super::app::LogFilter::Scan => record.kind == LogKind::Scan,
            super::app::LogFilter::Error => record.level == LogLevel::Error,
            super::app::LogFilter::System => record.kind == LogKind::Lifecycle,
        }
    }

    // ---- 后台事件与日志状态 ----

    fn on_status(&mut self, status: WorkerStatus) {
        let was_running = self.status.running;
        self.status = status;
        if !self.status.running {
            self.pause_requested = false;
            if was_running {
                self.running_config = None;
            }
        } else if self.running_config.is_none() {
            self.running_config = Some(self.saved_config.clone());
        }
    }

    fn on_record(&mut self, record: LogRecord) {
        let day = record.ts.date_naive();
        if day != self.view_day {
            // 跨午夜：若日志属于新的今天，直接按文件重载（该条已先写入文件）。
            if day == Local::now().date_naive() {
                self.switch_day(day);
            }
            return;
        }
        self.stats.add(&record);
        self.records.push_front(record);
        if self.records.len() > MAX_UI_LOGS {
            self.records.pop_back();
        }
        self.total_today += 1;
    }

    fn switch_day(&mut self, day: NaiveDate) {
        let view = load_day(&self.paths.logs_dir(), day, Some(MAX_UI_LOGS));
        self.view_day = day;
        self.records = view.records.into_iter().rev().collect();
        self.stats = view.stats;
        self.total_today = view.total_records;
        if let Some(err) = view.read_error {
            self.set_alert(AlertKind::Error, err, true);
        } else if view.skipped_lines > 0 {
            self.set_alert(
                AlertKind::Warning,
                format!(
                    "今日日志文件中有 {} 行损坏记录，已在统计中忽略。",
                    view.skipped_lines
                ),
                false,
            );
        }
    }

    pub(crate) fn check_rollover(&mut self) {
        let today = Local::now().date_naive();
        if today != self.view_day {
            self.switch_day(today);
        }
    }

    pub(crate) fn drain_events(&mut self) {
        while let Some(event) = self.worker.try_recv() {
            match event {
                WorkerEvent::Record(record) => self.on_record(*record),
                WorkerEvent::Status(status) => self.on_status(status),
                WorkerEvent::Notice(text) => self.set_alert(AlertKind::Error, text, true),
            }
        }
    }

    pub(crate) fn autosave_if_stopped(&mut self) {
        if self.status.running || self.pause_requested {
            return;
        }
        let Some(last_edit) = self.last_edit_at else {
            return;
        };
        if last_edit.elapsed() < AUTOSAVE_DELAY {
            return;
        }
        self.last_edit_at = None;
        if self.form == self.saved_config || self.form.validate_syntax().is_err() {
            return;
        }
        match self.form.save(&self.paths.config_file()) {
            Ok(()) => self.saved_config = self.form.clone(),
            Err(err) => self.set_alert(AlertKind::Error, format!("保存设置失败：{err}"), true),
        }
    }
}
