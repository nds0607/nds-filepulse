mod common;

use std::fs;
use std::time::{Duration as StdDuration, SystemTime};

use chrono::Local;
use common::{set_mtime, TestEnv};

use filepulse::engine::Engine;
use filepulse::logging::{LogKind, LogLevel};
use filepulse::state::CopyState;

#[test]
fn first_scan_copies_matching_files_preserves_tree_and_logs_timing() {
    let env = TestEnv::new("first-scan");
    env.write_source("a.pdf", b"alpha");
    env.write_source("sub/b.DOCX", b"beta-docx");
    env.write_source("skip.png", b"image");
    let cfg = env.config();
    let mut engine = env.engine();

    let first = engine.scan(&cfg);
    let summary = &first.summary;
    assert!(summary.error.is_none());
    assert_eq!(summary.total_files, 3);
    assert_eq!(summary.matched_files, 2);
    assert_eq!(summary.new_or_changed, 2);
    assert_eq!(summary.copied_files, 2);
    assert_eq!(summary.failed_files, 0);
    assert_eq!(summary.skipped_files, 0);
    assert_eq!(summary.copied_bytes, 5 + 9);
    assert_eq!(engine.scan_seq(), 1);

    assert_eq!(fs::read(env.dest.join("a.pdf")).unwrap(), b"alpha");
    assert_eq!(fs::read(env.dest.join("sub").join("b.DOCX")).unwrap(), b"beta-docx");
    assert!(!env.dest.join("skip.png").exists(), "类型不匹配的文件不得复制");
    assert!(!env.dest.join("sub").join("a.pdf").exists());

    let copy_records: Vec<_> = first
        .records
        .iter()
        .filter(|r| r.kind == LogKind::Copy && r.level == LogLevel::Success)
        .collect();
    assert_eq!(copy_records.len(), 2);
    for record in &copy_records {
        assert_eq!(record.ts.date_naive(), Local::now().date_naive());
        assert!(record.duration_us.is_some());
        assert!(record.size_bytes.unwrap() > 0);
        assert!(record.message.contains("已复制"));
        assert!(record.message.contains("耗时"));
        assert!(record.source.is_some() && record.destination.is_some());
        assert_eq!(record.scan_no, Some(1));
    }
    let last = first.records.last().unwrap();
    assert_eq!(last.kind, LogKind::Scan);
    assert_eq!(last.level, LogLevel::Info);
    assert!(last.message.contains("复制 2 个"));
    assert!(last.message.contains("第 1 次扫描完成"));
    assert!(last.duration_us.is_some());

    // 第二轮：相同指纹全部跳过，不重复复制，只产生一条摘要日志。
    let second = engine.scan(&cfg);
    assert_eq!(second.summary.matched_files, 2);
    assert_eq!(second.summary.new_or_changed, 0);
    assert_eq!(second.summary.copied_files, 0);
    assert_eq!(second.summary.skipped_files, 2);
    assert_eq!(second.records.len(), 1);
    assert!(second.records[0].message.contains("跳过未变化 2 个"));
    assert_eq!(engine.scan_seq(), 2);

    // 状态已落盘，可被新引擎加载并继续去重（模拟重启）。
    let saved = CopyState::load(&env.data.join("state.json")).unwrap().unwrap();
    assert_eq!(saved.len(), 2);
    let mut engine_after_restart = env.engine();
    let third = engine_after_restart.scan(&cfg);
    assert_eq!(third.summary.copied_files, 0);
    assert_eq!(third.summary.skipped_files, 2);
}

#[test]
fn changed_file_recopies_and_missing_destination_is_restored() {
    let env = TestEnv::new("changed");
    env.write_source("report.pdf", b"v1");
    let cfg = env.config();
    let mut engine = env.engine();
    assert_eq!(engine.scan(&cfg).summary.copied_files, 1);
    assert_eq!(fs::read(env.dest.join("report.pdf")).unwrap(), b"v1");

    // 目标被删除后，即便源文件未变化，也应自动补拷。
    fs::remove_file(env.dest.join("report.pdf")).unwrap();
    let restored = engine.scan(&cfg);
    assert_eq!(restored.summary.copied_files, 1);
    assert_eq!(restored.summary.skipped_files, 0);
    assert_eq!(fs::read(env.dest.join("report.pdf")).unwrap(), b"v1");

    // 源文件内容/大小改变：指纹变化，重新复制并覆盖目标。
    env.write_source("report.pdf", b"version-2-longer");
    let updated = engine.scan(&cfg);
    assert_eq!(updated.summary.copied_files, 1);
    assert_eq!(fs::read(env.dest.join("report.pdf")).unwrap(), b"version-2-longer");
    let copy = updated
        .records
        .iter()
        .find(|r| r.kind == LogKind::Copy && r.level == LogLevel::Success)
        .unwrap();
    assert_eq!(copy.size_bytes, Some(16));

    let idle = engine.scan(&cfg);
    assert_eq!(idle.summary.copied_files, 0);
    assert_eq!(idle.summary.skipped_files, 1);
}

#[test]
fn old_files_are_excluded_while_latest_window_and_today_work() {
    // 场景一：仅「最近 30 分钟」——两天前的旧文件被排除，10 分钟前的文件被复制。
    let env = TestEnv::new("windows");
    let old = env.write_source("old.pdf", b"old");
    let recent = env.write_source("recent.pdf", b"recent");
    let now = SystemTime::now();
    set_mtime(&old, now - StdDuration::from_secs(2 * 24 * 3600));
    set_mtime(&recent, now - StdDuration::from_secs(10 * 60));

    let mut cfg = env.config();
    cfg.match_today = false;
    cfg.match_latest = true;
    cfg.latest_minutes = 30;
    let mut engine = env.engine();
    let first = engine.scan(&cfg);
    assert_eq!(first.summary.total_files, 2);
    assert_eq!(first.summary.matched_files, 1);
    assert_eq!(first.summary.copied_files, 1);
    assert!(env.dest.join("recent.pdf").exists());
    assert!(!env.dest.join("old.pdf").exists());

    // 场景二：仅「今日」——今天创建的文件被复制，旧文件仍排除。
    let env_today = TestEnv::new("today");
    let old_today = env_today.write_source("old.pdf", b"old");
    set_mtime(&old_today, SystemTime::now() - StdDuration::from_secs(2 * 24 * 3600));
    env_today.write_source("fresh.pdf", b"fresh");
    env_today.write_source("fresh.png", b"image");
    let mut cfg_today = env_today.config();
    cfg_today.match_latest = false;
    let mut engine_today = env_today.engine();
    let result = engine_today.scan(&cfg_today);
    assert_eq!(result.summary.matched_files, 1);
    assert_eq!(result.summary.copied_files, 1);
    assert!(env_today.dest.join("fresh.pdf").exists());
    assert!(!env_today.dest.join("old.pdf").exists());
    assert!(!env_today.dest.join("fresh.png").exists());
}

#[test]
fn copy_disabled_only_logs_new_hits_once_and_never_creates_destination() {
    let env = TestEnv::new("detect-only");
    env.write_source("today.pdf", b"abc");
    let mut cfg = env.config();
    cfg.copy_enabled = false;
    cfg.dest_dir = String::new();
    let mut engine = env.engine();

    let first = engine.scan(&cfg);
    assert_eq!(first.summary.copied_files, 0);
    assert_eq!(first.summary.detected_files, 1);
    assert_eq!(first.summary.new_or_changed, 1);
    assert_eq!(first.summary.matched_files, 1);
    let detect: Vec<_> = first.records.iter().filter(|r| r.kind == LogKind::Detect).collect();
    assert_eq!(detect.len(), 1);
    assert_eq!(detect[0].level, LogLevel::Info);
    assert!(detect[0].message.contains("未启用复制"));
    assert!(detect[0].source.is_some());
    assert!(!env.dest.exists(), "关闭复制时不得创建本机目录");

    let second = engine.scan(&cfg);
    assert_eq!(second.summary.detected_files, 0);
    assert_eq!(second.summary.new_or_changed, 0);
    assert_eq!(second.summary.skipped_files, 1);
    assert_eq!(second.records.len(), 1);
}

#[test]
fn scan_error_is_logged_and_monitoring_can_recover_next_round() {
    let env = TestEnv::new("recover");
    let missing = env.source.join("later");
    let mut cfg = env.config();
    cfg.source_dir = missing.display().to_string();
    let mut engine = env.engine();

    let failed = engine.scan(&cfg);
    let summary = &failed.summary;
    assert!(summary.error.as_deref().unwrap().contains("无法访问"));
    assert_eq!(summary.copied_files, 0);
    assert_eq!(failed.records.len(), 1);
    assert_eq!(failed.records[0].level, LogLevel::Error);
    assert_eq!(failed.records[0].kind, LogKind::Scan);
    assert!(failed.records[0].message.contains("扫描中止"));
    assert!(failed.records[0].duration_us.is_some());

    // 目录恢复后，下一轮扫描自动恢复正常。
    fs::create_dir_all(&missing).unwrap();
    fs::write(missing.join("back.pdf"), b"back").unwrap();
    let recovered = engine.scan(&cfg);
    assert!(recovered.summary.error.is_none());
    assert_eq!(recovered.summary.copied_files, 1);
    assert_eq!(fs::read(env.dest.join("back.pdf")).unwrap(), b"back");
}

#[test]
fn corrupt_state_is_backed_up_and_engine_recovers() {
    let env = TestEnv::new("bad-state");
    let state_path = env.data.join("state.json");
    fs::write(&state_path, "{definitely-not-json").unwrap();
    let (mut engine, warnings) = Engine::new(state_path.clone(), env.data.join("logs"));
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].level, LogLevel::Warn);
    assert!(warnings[0].message.contains("状态文件"));
    assert!(state_path.with_extension("json.bak").exists());
    assert_eq!(engine.scan_seq(), 0);
    let cfg = env.config();
    env.write_source("x.pdf", b"x");
    assert_eq!(engine.scan(&cfg).summary.copied_files, 1);
    assert!(state_path.exists());
}
