mod common;

use std::fs;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use chrono::Local;
use common::TestEnv;

use filepulse::logging::{day_path, load_day, LogKind, LogLevel, LogRecord};
use filepulse::worker::{Command, WorkerEvent, WorkerHandle, WorkerStatus};

fn wait_for_record<F>(
    handle: &WorkerHandle,
    timeout: Duration,
    mut predicate: F,
) -> Option<LogRecord>
where
    F: FnMut(&LogRecord) -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        match handle.recv_timeout(left) {
            Ok(WorkerEvent::Record(record)) if predicate(&record) => return Some(*record),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

fn wait_for_status<F>(
    handle: &WorkerHandle,
    timeout: Duration,
    mut predicate: F,
) -> Option<WorkerStatus>
where
    F: FnMut(&WorkerStatus) -> bool,
{
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        match handle.recv_timeout(left) {
            Ok(WorkerEvent::Status(status)) if predicate(&status) => return Some(status),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

#[test]
fn worker_scans_on_interval_copies_new_files_and_pause_stops_scheduling() {
    let env = TestEnv::new("worker-interval");
    let mut cfg = env.config();
    cfg.interval_secs = 1;
    cfg.extensions = "txt".to_owned();
    cfg.match_today = true;
    cfg.match_latest = true;
    cfg.latest_minutes = 60;
    env.write_source("first.txt", b"one");

    let handle = WorkerHandle::spawn(env.paths());
    assert!(handle.send(Command::Start(cfg.clone())));

    // 启动后立即扫描并复制首文件；复制日志包含源/目标/耗时。
    let first_copy = wait_for_record(&handle, Duration::from_secs(5), |r| {
        r.kind == LogKind::Copy
            && r.level == LogLevel::Success
            && r.message.contains("first.txt")
    })
    .expect("首轮扫描应复制 first.txt");
    assert!(first_copy.destination.as_deref().unwrap().ends_with("first.txt"));
    assert!(first_copy.duration_us.is_some());
    let first_status = wait_for_status(&handle, Duration::from_secs(3), |s| {
        s.running && !s.scanning && s.next_scan_epoch_ms.is_some()
    })
    .expect("首轮结束后应报告下次扫描时间");
    assert_eq!(first_status.last_scan.as_ref().unwrap().copied_files, 1);

    // 不再发送任何命令，间隔 1 秒到期后应自动复制新增文件（验证定时调度）。
    env.write_source("second.txt", b"two");
    let second_copy = wait_for_record(&handle, Duration::from_secs(5), |r| {
        r.kind == LogKind::Copy && r.message.contains("second.txt")
    })
    .expect("定时器到期后应自动复制 second.txt");
    assert!(second_copy.destination.is_some());
    assert_eq!(fs::read(env.dest.join("first.txt")).unwrap(), b"one");
    assert_eq!(fs::read(env.dest.join("second.txt")).unwrap(), b"two");
    wait_for_status(&handle, Duration::from_secs(3), |s| {
        s.running && !s.scanning && s.next_scan_epoch_ms.is_some()
    })
    .expect("第二轮结束后应重新排期");

    // 暂停后不再自动扫描/复制。
    assert!(handle.send(Command::Pause));
    let paused = wait_for_status(&handle, Duration::from_secs(3), |s| !s.running && !s.scanning)
        .expect("暂停后应收到停止状态");
    assert!(paused.next_scan_epoch_ms.is_none());
    env.write_source("third.txt", b"three");
    let deadline = Instant::now() + Duration::from_millis(1800);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match handle.recv_timeout(left) {
            Ok(WorkerEvent::Record(record)) => {
                assert!(
                    !(record.kind == LogKind::Copy && record.message.contains("third.txt")),
                    "暂停后不应再复制新文件"
                );
                assert!(
                    !(record.kind == LogKind::Scan && record.message.contains("third.txt")),
                    "暂停后不应再产生扫描日志"
                );
            }
            Ok(WorkerEvent::Status(status)) => assert!(!status.scanning),
            Ok(WorkerEvent::Notice(text)) => panic!("unexpected worker notice: {text}"),
            Err(RecvTimeoutError::Timeout) => break,
            Err(RecvTimeoutError::Disconnected) => panic!("worker channel disconnected"),
        }
    }
    assert!(!env.dest.join("third.txt").exists(), "暂停期间新增文件不应被复制");

    // 退出时写入生命周期日志并落盘。
    assert!(handle.send(Command::Shutdown));
    let bye = wait_for_record(&handle, Duration::from_secs(2), |r| {
        r.kind == LogKind::Lifecycle && r.message.contains("程序退出")
    })
    .expect("退出应写入程序退出日志");
    assert_eq!(bye.message, "程序退出。");

    let today = Local::now().date_naive();
    let logs_dir = env.data.join("logs");
    let view = load_day(&logs_dir, today, None);
    assert_eq!(view.stats.copies, 2, "只应复制 first.txt 与 second.txt");
    assert!(view.stats.scans >= 2);
    assert_eq!(view.stats.errors, 0);
    let raw = fs::read_to_string(day_path(&logs_dir, today)).unwrap();
    assert!(raw.contains("\"kind\":\"copy\""));
    assert!(raw.contains("程序退出"));
}

#[test]
fn worker_update_applies_immediately_and_uses_new_interval() {
    let env = TestEnv::new("worker-update");
    let mut cfg = env.config();
    cfg.interval_secs = 30; // 初始间隔很长，用于证明 Update 不依赖旧倒计时
    cfg.extensions = "txt".to_owned();
    env.write_source("initial.txt", b"init");

    let handle = WorkerHandle::spawn(env.paths());
    assert!(handle.send(Command::Start(cfg.clone())));
    wait_for_record(&handle, Duration::from_secs(5), |r| {
        r.kind == LogKind::Copy && r.message.contains("initial.txt")
    })
    .expect("首轮应复制 initial.txt");
    wait_for_status(&handle, Duration::from_secs(3), |s| {
        s.running && !s.scanning && s.next_scan_epoch_ms.is_some()
    })
    .expect("首轮应完成");

    // 新增 pdf 并更新设置：类型改为 pdf、间隔改为 1 秒。
    env.write_source("new.pdf", b"pdf-content");
    let mut updated = cfg.clone();
    updated.extensions = "pdf".to_owned();
    updated.interval_secs = 1;
    let sent_at = Instant::now();
    assert!(handle.send(Command::Update(updated.clone())));
    let copy = wait_for_record(&handle, Duration::from_secs(3), |r| {
        r.kind == LogKind::Copy
            && r.level == LogLevel::Success
            && r.message.contains("new.pdf")
    })
    .expect("Update 应立即扫描并复制 new.pdf");
    assert!(sent_at.elapsed() < Duration::from_secs(3), "不应等待旧的 30 秒间隔");
    assert_eq!(fs::read(env.dest.join("new.pdf")).unwrap(), b"pdf-content");
    assert!(copy.message.contains("new.pdf"));
    let status = wait_for_status(&handle, Duration::from_secs(3), |s| {
        s.running && !s.scanning && s.next_scan_epoch_ms.is_some()
    })
    .expect("更新后的扫描应完成");
    let summary = status.last_scan.unwrap();
    assert_eq!(summary.total_files, 2);
    assert_eq!(summary.matched_files, 1);
    assert_eq!(summary.copied_files, 1);

    // 新间隔 1 秒生效：无需命令，约 1 秒后应出现下一轮扫描摘要（全部未变化跳过）。
    let next_summary = wait_for_record(&handle, Duration::from_secs(4), |r| {
        r.kind == LogKind::Scan && r.message.contains("次扫描完成")
    })
    .expect("更新后的 1 秒间隔应触发下一轮扫描");
    assert!(next_summary.message.contains("复制 0 个"));
    assert!(next_summary.message.contains("跳过未变化 1 个"));

    assert!(handle.send(Command::Pause));
    wait_for_status(&handle, Duration::from_secs(3), |s| !s.running && !s.scanning)
        .expect("应能暂停");
    assert!(handle.send(Command::Shutdown));
}
