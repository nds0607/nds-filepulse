mod common;

use std::fs::{self, OpenOptions};
use std::io::Write;

use chrono::{DateTime, Local, NaiveDate, TimeZone};
use common::TestEnv;

use filepulse::logging::{
    day_path, export_day_text, format_secs, format_size, load_day, prune_logs, DailyLogger,
    LogKind, LogLevel, LogRecord, LOG_RETENTION_DAYS,
};

fn local_time(day: NaiveDate, hour: u32, min: u32, sec: u32) -> DateTime<Local> {
    Local
        .from_local_datetime(&day.and_hms_opt(hour, min, sec).unwrap())
        .earliest()
        .expect("测试时间在本地时区必须存在")
}

#[test]
fn daily_logger_rotates_by_day_and_stats_and_export_are_complete() {
    let env = TestEnv::new("logging");
    let logs = env.data.join("logs");
    let day1 = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let day2 = day1.succ_opt().unwrap();
    let mut logger = DailyLogger::new(logs.clone());
    let records = [
        LogRecord::at(local_time(day1, 9, 0, 0), LogLevel::Success, LogKind::Copy, "已复制 a")
            .duration_us(1_500_000)
            .size_bytes(2048)
            .source("S:\\a.pdf")
            .destination("D:\\out\\a.pdf"),
        LogRecord::at(local_time(day1, 9, 0, 5), LogLevel::Error, LogKind::Copy, "复制失败 b")
            .duration_us(200_000)
            .size_bytes(10),
        LogRecord::at(local_time(day1, 9, 0, 6), LogLevel::Info, LogKind::Scan, "扫描完成")
            .duration_us(300_000),
        LogRecord::at(local_time(day1, 9, 0, 7), LogLevel::Info, LogKind::Detect, "命中 c")
            .size_bytes(5),
        LogRecord::at(local_time(day2, 0, 0, 1), LogLevel::Success, LogKind::Copy, "已复制 d")
            .duration_us(2_000_000)
            .size_bytes(1024),
    ];
    for record in &records {
        logger.append(record).unwrap();
    }
    assert!(day_path(&logs, day1).exists());
    assert!(day_path(&logs, day2).exists());

    let view = load_day(&logs, day1, None);
    assert!(view.read_error.is_none());
    assert_eq!(view.total_records, 4);
    assert_eq!(view.skipped_lines, 0);
    assert_eq!(view.stats.copies, 1);
    assert_eq!(view.stats.copied_bytes, 2048);
    assert_eq!(view.stats.copied_us, 1_500_000);
    assert_eq!(view.stats.scans, 1);
    assert_eq!(view.stats.errors, 1);
    assert_eq!(view.stats.detected, 1);
    assert_eq!(view.stats.avg_copy_us(), 1_500_000);

    // 界面限制条数：保留最近 2 条，但统计仍基于全部 4 条。
    let limited = load_day(&logs, day1, Some(2));
    assert_eq!(limited.records.len(), 2);
    assert_eq!(limited.total_records, 4);
    assert_eq!(limited.stats, view.stats);
    assert_eq!(limited.records[0].message, "扫描完成");
    assert_eq!(limited.records[1].message, "命中 c");

    let export_path = env.data.join("export").join("day1.txt");
    let exported = export_day_text(&logs, day1, &export_path).unwrap();
    assert_eq!(exported.total_records, 4);
    let text = fs::read_to_string(&export_path).unwrap();
    assert!(text.contains("今日复制：1 个文件（2.0 KB）"));
    assert!(text.contains("平均每次 1.500 秒"));
    assert!(text.contains("异常：1 条"));
    assert!(text.contains("[2026-12-20 09:00:00] [复制] [成功] 已复制 a"));
    assert!(text.contains("[2026-12-20 09:00:05] [复制] [错误] 复制失败 b"));
    assert!(!text.contains("已复制 d"), "导出只包含指定日期");

    // 损坏行被忽略且不影响其余日志与统计。
    let mut file = OpenOptions::new()
        .append(true)
        .open(day_path(&logs, day1))
        .unwrap();
    writeln!(file, "not-a-json-line").unwrap();
    drop(file);
    let after_corrupt = load_day(&logs, day1, None);
    assert_eq!(after_corrupt.total_records, 4);
    assert_eq!(after_corrupt.skipped_lines, 1);
    assert_eq!(after_corrupt.stats.copies, 1);

    let empty = load_day(&logs, NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(), None);
    assert!(empty.records.is_empty());
    assert_eq!(empty.stats, Default::default());

    assert_eq!(format_size(0), "0 B");
    assert_eq!(format_size(1023), "1023 B");
    assert_eq!(format_size(1024), "1.0 KB");
    assert_eq!(format_size(1536), "1.5 KB");
    assert_eq!(format_size(150 * 1024 * 1024), "150 MB");
    assert_eq!(format_secs(1_500_000), "1.500");
    assert_eq!(format_secs(350), "0.000");
}

#[test]
fn logs_older_than_retention_are_pruned_and_other_files_are_kept() {
    let env = TestEnv::new("retention");
    let logs = env.data.join("logs");
    fs::create_dir_all(&logs).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
    let keep_edge = today - chrono::Duration::days(LOG_RETENTION_DAYS - 1);
    let drop_edge = today - chrono::Duration::days(LOG_RETENTION_DAYS);
    let older = drop_edge - chrono::Duration::days(3);
    for day in [today, keep_edge, drop_edge, older] {
        fs::write(day_path(&logs, day), "{}\n").unwrap();
    }
    // 非按天日志、非法日期文件名与同名目录都不应被清理。
    fs::write(logs.join("notes.txt"), "keep").unwrap();
    fs::write(logs.join("2026-13-40.jsonl"), "not a day").unwrap();
    fs::create_dir_all(logs.join("2020-01-01.jsonl")).unwrap();

    let report = prune_logs(&logs, today, LOG_RETENTION_DAYS);
    assert_eq!(report.failed, Vec::new());
    assert_eq!(report.removed, vec![older, drop_edge]);
    assert!(day_path(&logs, today).exists());
    assert!(day_path(&logs, keep_edge).exists());
    assert!(!day_path(&logs, drop_edge).exists());
    assert!(!day_path(&logs, older).exists());
    assert!(logs.join("notes.txt").exists());
    assert!(logs.join("2026-13-40.jsonl").exists());
    assert!(logs.join("2020-01-01.jsonl").is_dir());

    // 幂等：再次清理无删除、无说明日志。
    let again = prune_logs(&logs, today, LOG_RETENTION_DAYS);
    assert!(again.removed.is_empty() && again.failed.is_empty());
    assert!(again.to_notice().is_none());
    let notice = report.to_notice().expect("有删除时应生成说明日志");
    assert!(notice.message.contains("已清理 2 个超过 30 天"));

    // 保留目录不存在时视为无事发生。
    let missing = prune_logs(&env.data.join("no-such-logs"), today, LOG_RETENTION_DAYS);
    assert!(missing.removed.is_empty() && missing.failed.is_empty());
}

#[test]
fn daily_logger_prunes_expired_logs_on_first_write_and_day_rollover() {
    let env = TestEnv::new("retention-auto");
    let logs = env.data.join("logs");
    fs::create_dir_all(&logs).unwrap();
    let day1 = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
    let day2 = day1.succ_opt().unwrap();
    let expired_at_start = day1 - chrono::Duration::days(LOG_RETENTION_DAYS + 2);
    fs::write(day_path(&logs, expired_at_start), "{}\n").unwrap();
    // day2 视角下已过期、但 day1 视角下仍应保留的边界文件。
    let expires_tomorrow = day2 - chrono::Duration::days(LOG_RETENTION_DAYS);
    fs::write(day_path(&logs, expires_tomorrow), "{}\n").unwrap();

    let mut logger = DailyLogger::new(logs.clone());
    let first = LogRecord::at(
        local_time(day1, 9, 0, 0),
        LogLevel::Info,
        LogKind::Lifecycle,
        "开始",
    );
    logger.append(&first).unwrap();
    assert!(!day_path(&logs, expired_at_start).exists(), "首次写入应清理过期日志");
    assert!(day_path(&logs, expires_tomorrow).exists(), "未超过保留期的日志必须保留");

    let next = LogRecord::at(
        local_time(day2, 0, 0, 1),
        LogLevel::Info,
        LogKind::Lifecycle,
        "跨日",
    );
    logger.append(&next).unwrap();
    assert!(day_path(&logs, day1).exists());
    assert!(day_path(&logs, day2).exists());
    assert!(
        !day_path(&logs, expires_tomorrow).exists(),
        "跨日新建日志文件时应再次清理过期日志"
    );
}

#[test]
fn record_detail_text_contains_time_timing_and_paths() {
    let day = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let record = LogRecord::at(
        local_time(day, 9, 8, 7),
        LogLevel::Success,
        LogKind::Copy,
        "已复制「a.pdf」→ D:\\out\\a.pdf（2.0 KB，耗时 0.003 秒）",
    )
    .duration_us(3_000)
    .size_bytes(2048)
    .source("S:\\a.pdf")
    .destination("D:\\out\\a.pdf");
    assert_eq!(record.time_text(), "09:08:07");
    let detail = record.detail_text();
    assert!(detail.contains("2026-12-20 09:08:07"));
    assert!(detail.contains("耗时：0.003 秒"));
    assert!(detail.contains("源路径：S:\\a.pdf"));
    assert!(detail.contains("目标路径：D:\\out\\a.pdf"));
    assert!(detail.contains("大小：2.0 KB（2048 字节）"));
}
