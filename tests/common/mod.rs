#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use filepulse::config::Config;
use filepulse::engine::Engine;
use filepulse::paths::AppPaths;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// 每个测试独立的临时目录：source / dest / data，结束时自动清理。
pub struct TestEnv {
    pub root: PathBuf,
    pub source: PathBuf,
    pub dest: PathBuf,
    pub data: PathBuf,
}

impl TestEnv {
    pub fn new(tag: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "filepulse-test-{tag}-{}-{id}-{nanos}",
            std::process::id()
        ));
        let source = root.join("source");
        let dest = root.join("dest");
        let data = root.join("data");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&data).unwrap();
        Self { root, source, dest, data }
    }

    pub fn paths(&self) -> AppPaths {
        AppPaths::at(&self.data)
    }

    /// 默认配置：目标=source，本机复制目录=dest，仅按「今日 + 类型 pdf/docx」匹配。
    pub fn config(&self) -> Config {
        Config {
            source_dir: self.source.display().to_string(),
            dest_dir: self.dest.display().to_string(),
            copy_enabled: true,
            interval_secs: 10,
            extensions: "pdf, docx".to_owned(),
            match_today: true,
            match_latest: false,
            latest_minutes: 60,
            auto_start: false,
        }
    }

    pub fn write_source(&self, relative: &str, content: &[u8]) -> PathBuf {
        let path = self.source.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, content).unwrap();
        path
    }

    pub fn engine(&self) -> Engine {
        let (engine, warnings) =
            Engine::new(self.data.join("state.json"), self.data.join("logs"));
        assert!(warnings.is_empty(), "unexpected startup warnings: {warnings:?}");
        engine
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn set_mtime(path: &Path, time: SystemTime) {
    filetime::set_file_mtime(path, filetime::FileTime::from_system_time(time)).unwrap();
}
