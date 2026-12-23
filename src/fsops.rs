//! 文件系统操作：递归枚举候选文件、带耗时的原子覆盖复制。

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::{DateTime, Local};

use crate::matcher::{ExtensionFilter, TimeRule};
use crate::paths::clean_path;
use crate::state::FileSig;

/// 通过类型与时间条件的候选文件。
#[derive(Clone, Debug)]
pub struct CandidateFile {
    pub path: PathBuf,
    pub relative: PathBuf,
    pub modified: DateTime<Local>,
    pub sig: FileSig,
}

/// 一次目录枚举的结果；读取失败的子目录不中断整个扫描，而是记录为提示。
#[derive(Debug, Default)]
pub struct Collected {
    pub files: Vec<CandidateFile>,
    /// 枚举到的普通文件总数（含类型不匹配或时间不匹配的文件）。
    pub total_files: usize,
    pub warnings: Vec<String>,
}

/// 递归枚举目标目录（不跟随符号链接/目录联接，避免循环）。
/// 先做类型过滤，再读取修改时间，减少无关文件的元数据访问。
pub fn collect_files(
    root: &Path,
    filter: &ExtensionFilter,
    time_rule: &TimeRule,
    now: DateTime<Local>,
) -> Collected {
    let mut out = Collected::default();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(err) => {
                out.warnings.push(format!("无法读取目录 {}：{err}", clean_path(&dir)));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(err) => {
                    out.warnings
                        .push(format!("读取目录项失败（{}）：{err}", clean_path(&dir)));
                    continue;
                }
            };
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(err) => {
                    out.warnings
                        .push(format!("读取文件类型失败 {}：{err}", clean_path(&path)));
                    continue;
                }
            };
            if file_type.is_dir() {
                stack.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue; // 跳过符号链接、目录联接等特殊项
            }
            out.total_files += 1;
            if !filter.matches(&path) {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(err) => {
                    out.warnings
                        .push(format!("读取文件信息失败 {}：{err}", clean_path(&path)));
                    continue;
                }
            };
            let mtime = match meta.modified() {
                Ok(mtime) => mtime,
                Err(err) => {
                    out.warnings
                        .push(format!("读取修改时间失败 {}：{err}", clean_path(&path)));
                    continue;
                }
            };
            let modified: DateTime<Local> = mtime.into();
            if !time_rule.matches(now, modified) {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .map(Path::to_path_buf)
                .unwrap_or_else(|_| PathBuf::from(entry.file_name()));
            let sig = FileSig::from_modified(mtime, meta.len());
            out.files.push(CandidateFile { path, relative, modified, sig });
        }
    }
    // 按修改时间升序处理，较早变化的文件先归档，日志顺序稳定可预测。
    out.files.sort_by(|a, b| {
        a.modified
            .cmp(&b.modified)
            .then_with(|| a.relative.cmp(&b.relative))
    });
    out
}

#[derive(Debug)]
pub struct CopyOutcome {
    pub bytes: u64,
    pub duration_us: u64,
}

#[derive(Debug)]
pub struct CopyFailure {
    pub error: io::Error,
    pub duration_us: u64,
}

/// 复制单个文件到目标路径（自动创建父目录），并返回实际复制字节数与耗时。
///
/// 采用「同目录临时文件 → 重命名覆盖」策略：即使目标已存在也会被完整替换，
/// 复制中途失败不会留下半截目标文件。临时名包含进程号，避免多实例互相覆盖。
pub fn copy_atomic(src: &Path, dst: &Path) -> Result<CopyOutcome, CopyFailure> {
    let started = Instant::now();
    match copy_inner(src, dst) {
        Ok(bytes) => Ok(CopyOutcome {
            bytes,
            duration_us: elapsed_us(started),
        }),
        Err(error) => Err(CopyFailure {
            error,
            duration_us: elapsed_us(started),
        }),
    }
}

fn copy_inner(src: &Path, dst: &Path) -> io::Result<u64> {
    let parent = dst
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "目标路径没有父目录"))?;
    fs::create_dir_all(parent)?;
    let tmp = temp_path(dst)?;
    let bytes = match fs::copy(src, &tmp) {
        Ok(bytes) => bytes,
        Err(err) => {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
    };
    if let Err(err) = replace_file(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(bytes)
}

fn elapsed_us(started: Instant) -> u64 {
    started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64
}

fn temp_path(dst: &Path) -> io::Result<PathBuf> {
    let name = dst
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "目标路径缺少文件名"))?;
    let mut tmp_name = OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(format!(".filepulse-{}.part", std::process::id()));
    Ok(dst.with_file_name(tmp_name))
}

fn replace_file(tmp: &Path, dst: &Path) -> io::Result<()> {
    match fs::rename(tmp, dst) {
        Ok(()) => Ok(()),
        Err(first) => {
            if dst.exists() {
                fs::remove_file(dst)?;
                fs::rename(tmp, dst).map_err(|err| {
                    io::Error::new(
                        err.kind(),
                        format!("替换目标文件失败：{err}（首次重命名：{first}）"),
                    )
                })
            } else {
                Err(first)
            }
        }
    }
}
