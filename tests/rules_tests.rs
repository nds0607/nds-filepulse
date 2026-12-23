mod common;

use std::fs;
use std::path::Path;
use std::time::Duration as StdDuration;

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone};
use common::TestEnv;

use filepulse::config::Config;
use filepulse::matcher::{ExtensionFilter, TimeRule};
use filepulse::paths::clean_path;

fn local_time(day: NaiveDate, hour: u32, min: u32, sec: u32) -> DateTime<Local> {
    Local
        .from_local_datetime(&day.and_hms_opt(hour, min, sec).unwrap())
        .earliest()
        .expect("测试时间在本地时区必须存在")
}

#[test]
fn extension_filter_accepts_manual_forms_and_rejects_invalid_tokens() {
    assert!(ExtensionFilter::parse("").unwrap().is_all());
    assert!(ExtensionFilter::parse("  *  ").unwrap().is_all());
    let all = ExtensionFilter::parse("").unwrap();
    assert!(all.matches(Path::new("anything.bin")));
    assert!(all.matches(Path::new("no_extension")));

    let filter = ExtensionFilter::parse("PDF, .Docx；*.xlsx  txt").unwrap();
    assert_eq!(filter.summary(), "docx、pdf、txt、xlsx");
    assert_eq!(filter.count(), Some(4));
    assert!(filter.matches(Path::new("a.pdf")));
    assert!(filter.matches(Path::new("A.PDF")));
    assert!(filter.matches(Path::new("dir/b.DOCX")));
    assert!(filter.matches(Path::new("c.Xlsx")));
    assert!(!filter.matches(Path::new("a.png")));
    assert!(!filter.matches(Path::new("pdf")));
    assert!(!filter.matches(Path::new("archive.pdf.bak")));

    for bad in ["pdf, *.tar.gz", "a/b", "..", "p*f", "*."] {
        assert!(ExtensionFilter::parse(bad).is_err(), "应拒绝非法类型: {bad}");
    }
}

#[test]
fn time_rule_handles_today_latest_boundaries_and_or_semantics() {
    let day = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
    let yesterday = day.pred_opt().unwrap();
    let today_rule = TimeRule::new(true, false, StdDuration::from_secs(3600));
    assert!(today_rule.matches(local_time(day, 10, 0, 0), local_time(day, 0, 0, 1)));
    assert!(!today_rule.matches(local_time(day, 10, 0, 0), local_time(yesterday, 23, 59, 59)));

    let latest = TimeRule::new(false, true, StdDuration::from_secs(30 * 60));
    let now = local_time(day, 10, 0, 0);
    assert!(latest.matches(now, local_time(day, 9, 30, 0)), "恰好等于窗口边界应命中");
    assert!(!latest.matches(now, local_time(day, 9, 29, 59)));
    assert!(latest.matches(now, local_time(day, 10, 0, 5)), "未来时间偏差应算最新");

    let exact = TimeRule::new(false, true, StdDuration::from_secs(60));
    let cutoff = now - Duration::seconds(60);
    assert!(exact.matches(now, cutoff));
    assert!(!exact.matches(now, cutoff - Duration::nanoseconds(1)));

    // 同时勾选为「或」：跨午夜时，昨日 23:30 距 00:10 仅 40 分钟，应命中最新。
    let or_rule = TimeRule::new(true, true, StdDuration::from_secs(60 * 60));
    assert!(or_rule.matches(local_time(day, 0, 10, 0), local_time(yesterday, 23, 30, 0)));
    assert!(!or_rule.matches(local_time(day, 0, 10, 0), local_time(yesterday, 22, 0, 0)));
    assert_eq!(or_rule.summary(), "今日修改，或最近 60 分钟内修改");
    assert_eq!(
        TimeRule::new(false, false, StdDuration::from_secs(60)).summary(),
        "未设置时间条件"
    );
}

#[test]
fn config_validation_and_resolve_protect_against_self_copy() {
    let env = TestEnv::new("config");
    let mut cfg = env.config();
    cfg.source_dir = "  ".to_owned();
    assert!(cfg.validate_syntax().unwrap_err().contains("目标文件夹"));

    let mut cfg = env.config();
    cfg.match_today = false;
    cfg.match_latest = false;
    assert!(cfg.validate_syntax().unwrap_err().contains("至少勾选"));

    let mut cfg = env.config();
    cfg.interval_secs = 0;
    assert!(cfg.validate_syntax().unwrap_err().contains("扫描间隔"));

    let mut cfg = env.config();
    cfg.extensions = "pdf, *.tar.gz".to_owned();
    assert!(cfg.validate_syntax().is_err());

    // 未启用复制时允许本机目录留空，且 resolve 不会创建目标目录。
    let mut cfg = env.config();
    cfg.copy_enabled = false;
    cfg.dest_dir = String::new();
    assert!(cfg.validate_syntax().is_ok());
    assert!(cfg.resolve().unwrap().dest_root.is_none());

    // 复制目录不能等于或位于目标目录内部，并且在创建目录之前就应拒绝。
    let mut cfg = env.config();
    cfg.dest_dir = env.source.join("nested").display().to_string();
    let err = cfg.resolve().unwrap_err();
    assert!(err.contains("不能"), "错误信息应明确: {err}");
    assert!(!env.source.join("nested").exists(), "非法配置不应产生子目录副作用");

    let mut cfg = env.config();
    cfg.dest_dir = env.source.join("sub").join("..").display().to_string();
    assert!(cfg.resolve().is_err(), "经由 .. 回到目标目录也必须拒绝");
    assert!(!env.source.join("sub").exists());

    // 目标目录不存在时给出明确错误，本机复制目录也不应被提前创建。
    cfg = env.config();
    cfg.source_dir = env.root.join("no-such-source").display().to_string();
    assert!(cfg.resolve().unwrap_err().contains("无法访问"));
}

#[test]
fn config_roundtrip_and_missing_fields_use_defaults() {
    let env = TestEnv::new("config-roundtrip");
    let path = env.data.join("config.json");
    assert!(Config::load(&path).unwrap().is_none());

    let mut cfg = env.config();
    cfg.interval_secs = 25;
    cfg.extensions = "txt, csv".to_owned();
    cfg.save(&path).unwrap();
    assert_eq!(Config::load(&path).unwrap().unwrap(), cfg);

    fs::write(&path, r#"{"source_dir":"D:\\Data","interval_secs":3}"#).unwrap();
    let loaded = Config::load(&path).unwrap().unwrap();
    assert_eq!(loaded.source_dir, r"D:\Data");
    assert_eq!(loaded.interval_secs, 3);
    assert_eq!(loaded.latest_minutes, Config::default().latest_minutes);
    assert!(loaded.copy_enabled);

    fs::write(&path, "{broken").unwrap();
    assert!(Config::load(&path).unwrap_err().contains("格式错误"));
}

#[test]
fn clean_path_strips_windows_verbatim_prefixes() {
    assert_eq!(clean_path(Path::new(r"\\?\D:\data\a.pdf")), r"D:\data\a.pdf");
    assert_eq!(
        clean_path(Path::new(r"\\?\UNC\server\share\a.pdf")),
        r"\\server\share\a.pdf"
    );
    assert_eq!(clean_path(Path::new(r"D:\already\clean.pdf")), r"D:\already\clean.pdf");
}
