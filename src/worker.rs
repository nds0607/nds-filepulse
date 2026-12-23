//! 后台调度线程：按间隔执行扫描，并通过消息通道与 GUI 解耦。
//!
//! 时序约定：单线程串行执行「扫描 → 等待间隔 → 扫描」，不会出现两轮扫描并发写同一去重状态。
//! 下一轮扫描从上一轮结束后开始计时（固定延迟），并在扫描期间向界面报告 `scanning = true`。

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::Local;

use crate::config::Config;
use crate::engine::{Engine, ScanSummary};
use crate::logging::{
    prune_logs, DailyLogger, LogKind, LogLevel, LogRecord, LOG_RETENTION_DAYS,
};
use crate::paths::AppPaths;

/// 后台线程状态快照，界面据此显示运行状态与倒计时。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerStatus {
    pub running: bool,
    pub scanning: bool,
    /// 下一次自动扫描的预计时间（Unix 毫秒）；仅运行且未在扫描时有值。
    pub next_scan_epoch_ms: Option<u64>,
    pub last_scan: Option<ScanSummary>,
}

/// 后台线程推送给界面的事件。
#[derive(Debug)]
pub enum WorkerEvent {
    /// 一条已写入（或尝试写入）日志文件的日志，界面直接追加展示。
    Record(Box<LogRecord>),
    Status(WorkerStatus),
    /// 非日志类的基础设施错误（例如日志目录不可写），由界面提示用户。
    Notice(String),
}

/// 界面发给后台线程的命令。
pub enum Command {
    Start(Config),
    /// 在运行中应用新设置，并立即扫描一次、重置倒计时。
    Update(Config),
    Pause,
    /// 立即扫描一次；运行中会重置倒计时，暂停状态下不改变运行状态。
    ScanNow(Config),
    Shutdown,
}

/// 后台线程句柄：持有命令发送端与事件接收端。
pub struct WorkerHandle {
    cmd_tx: Sender<Command>,
    events: Receiver<WorkerEvent>,
}

impl WorkerHandle {
    pub fn spawn(paths: AppPaths) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
        let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();
        let thread_evt = evt_tx.clone();
        let spawned = thread::Builder::new()
            .name("filepulse-worker".to_owned())
            .spawn(move || worker_main(paths, cmd_rx, thread_evt));
        if let Err(err) = spawned {
            let _ = evt_tx.send(WorkerEvent::Notice(format!(
                "无法启动后台监控线程：{err}。请重启程序。"
            )));
        }
        Self { cmd_tx, events: evt_rx }
    }

    /// 发送命令；后台线程已退出时返回 `false`。
    pub fn send(&self, command: Command) -> bool {
        self.cmd_tx.send(command).is_ok()
    }

    /// 非阻塞取出一个事件。
    pub fn try_recv(&self) -> Option<WorkerEvent> {
        self.events.try_recv().ok()
    }

    /// 阻塞等待事件，供集成测试或未来的 CLI 嵌入使用。
    pub fn recv_timeout(
        &self,
        timeout: Duration,
    ) -> Result<WorkerEvent, RecvTimeoutError> {
        self.events.recv_timeout(timeout)
    }
}

fn worker_main(paths: AppPaths, rx: Receiver<Command>, tx: Sender<WorkerEvent>) {
    // 启动时先清理超过保留期的历史日志，并在工作日志中留下一条说明。
    let report = prune_logs(
        &paths.logs_dir(),
        Local::now().date_naive(),
        LOG_RETENTION_DAYS,
    );
    let (mut engine, startup_records) = Engine::new(paths.state_file(), paths.logs_dir());
    for record in startup_records.into_iter().chain(report.to_notice()) {
        emit_record(&tx, engine.logger_mut(), record);
    }

    let mut running = false;
    let mut active: Option<Config> = None;
    let mut next_due: Option<Instant> = None;
    let mut last_scan: Option<ScanSummary> = None;
    send_status(&tx, running, false, None, &last_scan);

    loop {
        let command = if running {
            let deadline = next_due.unwrap_or_else(Instant::now);
            let now = Instant::now();
            if now >= deadline {
                if let Some(cfg) = active.clone() {
                    perform_scan(&tx, &mut engine, &cfg, running, &mut last_scan);
                    next_due = Some(Instant::now() + interval_of(&cfg));
                    send_status(&tx, running, false, next_due, &last_scan);
                } else {
                    running = false;
                    next_due = None;
                    send_status(&tx, running, false, None, &last_scan);
                }
                continue;
            }
            match rx.recv_timeout(deadline.saturating_duration_since(now)) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => Command::Shutdown,
            }
        } else {
            match rx.recv() {
                Ok(command) => command,
                Err(_) => break,
            }
        };

        match command {
            Command::Start(cfg) => {
                active = Some(cfg.clone());
                running = true;
                let message = format!(
                    "开始监控：每 {} 秒扫描「{}」；类型：{}；条件：{}；{}。",
                    cfg.interval_secs,
                    cfg.source_dir.trim(),
                    cfg.extension_summary(),
                    cfg.rule_summary(),
                    cfg.destination_summary()
                );
                emit_record(
                    &tx,
                    engine.logger_mut(),
                    LogRecord::new(LogLevel::Info, LogKind::Lifecycle, message),
                );
                perform_scan(&tx, &mut engine, &cfg, true, &mut last_scan);
                next_due = Some(Instant::now() + interval_of(&cfg));
                send_status(&tx, running, false, next_due, &last_scan);
            }
            Command::Update(cfg) => {
                let was_running = running;
                active = Some(cfg.clone());
                if was_running {
                    let message = format!(
                        "设置已更新并立即生效：每 {} 秒扫描「{}」；类型：{}；条件：{}；{}。",
                        cfg.interval_secs,
                        cfg.source_dir.trim(),
                        cfg.extension_summary(),
                        cfg.rule_summary(),
                        cfg.destination_summary()
                    );
                    emit_record(
                        &tx,
                        engine.logger_mut(),
                        LogRecord::new(LogLevel::Info, LogKind::Lifecycle, message),
                    );
                    perform_scan(&tx, &mut engine, &cfg, true, &mut last_scan);
                    next_due = Some(Instant::now() + interval_of(&cfg));
                    send_status(&tx, true, false, next_due, &last_scan);
                }
            }
            Command::Pause => {
                if running {
                    running = false;
                    next_due = None;
                    emit_record(
                        &tx,
                        engine.logger_mut(),
                        LogRecord::new(
                            LogLevel::Info,
                            LogKind::Lifecycle,
                            "监控已暂停：不再自动扫描；复制去重状态与工作日志已保留。",
                        ),
                    );
                }
                send_status(&tx, false, false, None, &last_scan);
            }
            Command::ScanNow(cfg) => {
                active = Some(cfg.clone());
                let keep_running = running;
                perform_scan(&tx, &mut engine, &cfg, keep_running, &mut last_scan);
                next_due = if keep_running {
                    Some(Instant::now() + interval_of(&cfg))
                } else {
                    None
                };
                send_status(&tx, running, false, next_due, &last_scan);
            }
            Command::Shutdown => {
                let message = if running {
                    "程序退出：监控已停止。"
                } else {
                    "程序退出。"
                };
                emit_record(
                    &tx,
                    engine.logger_mut(),
                    LogRecord::new(LogLevel::Info, LogKind::Lifecycle, message),
                );
                break;
            }
        }
    }
}

fn perform_scan(
    tx: &Sender<WorkerEvent>,
    engine: &mut Engine,
    cfg: &Config,
    running: bool,
    last_scan: &mut Option<ScanSummary>,
) {
    send_status(tx, running, true, None, last_scan);
    let outcome = engine.scan(cfg);
    let mut first_log_error: Option<String> = None;
    for record in outcome.records {
        if let Err(err) = engine.logger_mut().append(&record) {
            if first_log_error.is_none() {
                first_log_error = Some(err.to_string());
            }
        }
        let _ = tx.send(WorkerEvent::Record(Box::new(record)));
    }
    if let Some(err) = first_log_error {
        let _ = tx.send(WorkerEvent::Notice(format!(
            "写入日志文件失败：{err}。界面仍会显示本次日志，但重启后可能丢失。"
        )));
    }
    *last_scan = Some(outcome.summary);
}

fn emit_record(tx: &Sender<WorkerEvent>, logger: &mut DailyLogger, record: LogRecord) {
    let mut log_error: Option<String> = None;
    if let Err(err) = logger.append(&record) {
        log_error = Some(err.to_string());
    }
    let _ = tx.send(WorkerEvent::Record(Box::new(record)));
    if let Some(err) = log_error {
        let _ = tx.send(WorkerEvent::Notice(format!(
            "写入日志文件失败：{err}。界面仍会显示本次日志，但重启后可能丢失。"
        )));
    }
}

fn send_status(
    tx: &Sender<WorkerEvent>,
    running: bool,
    scanning: bool,
    next_due: Option<Instant>,
    last_scan: &Option<ScanSummary>,
) {
    let next_scan_epoch_ms = next_due.map(|deadline| {
        let remaining = deadline.saturating_duration_since(Instant::now());
        epoch_ms(SystemTime::now() + remaining)
    });
    let _ = tx.send(WorkerEvent::Status(WorkerStatus {
        running,
        scanning,
        next_scan_epoch_ms,
        last_scan: last_scan.clone(),
    }));
}

fn interval_of(cfg: &Config) -> Duration {
    Duration::from_secs(cfg.interval_secs.max(1))
}

fn epoch_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
