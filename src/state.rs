//! 已处理文件指纹状态：保证同一文件未变化时不会在每轮扫描中重复复制。

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::paths::atomic_write;

/// 文件指纹：修改时间（秒 + 纳秒）+ 大小。任一项变化即视为「有新变更」。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSig {
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub size: u64,
}

impl FileSig {
    pub fn from_modified(modified: SystemTime, size: u64) -> Self {
        match modified.duration_since(UNIX_EPOCH) {
            Ok(d) => Self {
                mtime_secs: d.as_secs() as i64,
                mtime_nanos: d.subsec_nanos(),
                size,
            },
            Err(err) => {
                let d = err.duration();
                let secs = d.as_secs() as i64;
                let nanos = d.subsec_nanos();
                if nanos == 0 {
                    Self { mtime_secs: -secs, mtime_nanos: 0, size }
                } else {
                    Self { mtime_secs: -secs - 1, mtime_nanos: 1_000_000_000 - nanos, size }
                }
            }
        }
    }
}

/// 某个源文件最近一次被处理的结果。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandledEntry {
    pub sig: FileSig,
    /// 是否已复制到本机目录（`false` 表示仅检测记录）。
    #[serde(default)]
    pub copied: bool,
    /// 最近一次成功复制的目标完整路径（展示形式），用于检测目标是否被移动或删除。
    #[serde(default)]
    pub dest_path: Option<String>,
}

/// 全部已处理文件的状态表，键为规范化源路径，值包含指纹与复制信息。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CopyState {
    #[serde(default)]
    pub entries: BTreeMap<String, HandledEntry>,
}

impl CopyState {
    /// 读取状态文件；不存在返回 `Ok(None)`，损坏返回错误由调用方记录并重建。
    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str::<Self>(&text)
                .map(Some)
                .map_err(|e| format!("状态文件格式错误：{e}")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("读取状态文件失败：{e}")),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = serde_json::to_string(self).map_err(io::Error::other)?;
        atomic_write(path, text.as_bytes())
    }

    /// 是否可跳过当前文件。
    ///
    /// - 启用复制：指纹相同、此前复制成功、目标路径未变且目标文件仍存在时才跳过。
    ///   若目标被删除/移动，或复制目录改变，会自动补拷。
    /// - 未启用复制：同一指纹已经命中记录过即跳过，避免每轮重复写日志。
    pub fn should_skip(&self, source_key: &str, sig: FileSig, dest_display: Option<&str>) -> bool {
        let Some(entry) = self.entries.get(source_key) else {
            return false;
        };
        if entry.sig != sig {
            return false;
        }
        match dest_display {
            Some(dest) => {
                entry.copied && entry.dest_path.as_deref() == Some(dest) && Path::new(dest).is_file()
            }
            None => true,
        }
    }

    pub fn mark_copied(&mut self, source_key: String, sig: FileSig, dest_display: String) {
        self.entries.insert(
            source_key,
            HandledEntry { sig, copied: true, dest_path: Some(dest_display) },
        );
    }

    pub fn mark_detected(&mut self, source_key: String, sig: FileSig) {
        self.entries.insert(
            source_key,
            HandledEntry { sig, copied: false, dest_path: None },
        );
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
