//! 应用数据目录、路径显示与通用文件操作。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// 应用数据目录名（位于用户本地应用数据目录下）。
pub const APP_DIR_NAME: &str = "FilePulse";

/// 应用数据路径集合。可通过 `--data-dir` 或环境变量 `FILEPULSE_DATA_DIR` 覆盖。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// 解析数据目录：显式参数 > 环境变量 > 平台默认目录。
    pub fn discover(override_dir: Option<PathBuf>) -> Self {
        if let Some(dir) = override_dir {
            return Self { root: dir };
        }
        if let Ok(value) = std::env::var("FILEPULSE_DATA_DIR") {
            if !value.trim().is_empty() {
                return Self { root: PathBuf::from(value) };
            }
        }
        let base = if cfg!(target_os = "windows") {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        };
        let root = base
            .unwrap_or_else(|| std::env::temp_dir())
            .join(APP_DIR_NAME);
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn state_file(&self) -> PathBuf {
        self.root.join("state.json")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// 确保数据目录与日志目录存在。
    pub fn ensure(&self) -> io::Result<()> {
        fs::create_dir_all(self.logs_dir())
    }
}

/// 默认的本机复制目录：`文档\FilePulseReceived`。
pub fn default_destination() -> String {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    clean_path(&home.join("Documents").join("FilePulseReceived"))
}

/// 去掉 Windows `\\?\` 扩展前缀，便于界面与日志展示真实路径。
pub fn clean_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        text.into_owned()
    }
}

/// 原子写入：先写同目录临时文件，再重命名覆盖，避免半截文件。
pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "file".into());
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    fs::write(&tmp, data)?;
    if let Err(first) = fs::rename(&tmp, path) {
        // Windows 上目标被占用或已存在时，降级为删除后重命名。
        if path.exists() {
            if let Err(err) = fs::remove_file(path).and_then(|_| fs::rename(&tmp, path)) {
                let _ = fs::remove_file(&tmp);
                return Err(io::Error::new(
                    err.kind(),
                    format!("替换文件失败：{err}（首次重命名：{first}）"),
                ));
            }
        } else {
            let _ = fs::remove_file(&tmp);
            return Err(first);
        }
    }
    Ok(())
}

/// 在系统文件管理器中打开目录。
pub fn open_in_explorer(path: &Path) -> io::Result<()> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("explorer.exe");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.spawn().map(|_| ())
}
