//! 构建脚本：把 assets/icon.ico 编译为 COFF 资源对象并链接进程序，使 exe 自带图标资源。
//!
//! 不依赖 windres / rc.exe：直接生成只含 `.rsrc` 段的 COFF 目标文件，资源树结构与
//! windres 输出一致（RT_ICON 3、RT_GROUP_ICON 14，语言 0x0409），数据入口的 RVA
//! 由链接器通过 IMAGE_REL_AMD64_ADDR32NB 重定位完成。

use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const LANG_EN_US: u32 = 0x0409;
const SUBDIR_FLAG: u32 = 0x8000_0000;
const REL_ADDR32NB: u16 = 3;
const RSRC_CHARACTERISTICS: u32 = 0x4000_0040; // INITIALIZED_DATA | MEM_READ

struct IcoEntry {
    width: u8,
    height: u8,
    planes: u16,
    bit_count: u16,
    blob: Vec<u8>,
}

fn parse_ico(bytes: &[u8]) -> Vec<IcoEntry> {
    let u16_at = |off: usize| u16::from_le_bytes([bytes[off], bytes[off + 1]]);
    let u32_at = |off: usize| {
        u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
    };
    let count = u16_at(4) as usize;
    (0..count)
        .map(|i| {
            let base = 6 + i * 16;
            let size = u32_at(base + 8) as usize;
            let offset = u32_at(base + 12) as usize;
            IcoEntry {
                width: bytes[base],
                height: bytes[base + 1],
                planes: u16_at(base + 4),
                bit_count: u16_at(base + 6),
                blob: bytes[offset..offset + size].to_vec(),
            }
        })
        .collect()
}

/// 生成资源段内容与需要重定位的数据入口偏移（相对段起点）。
fn build_rsrc(icons: &[IcoEntry]) -> (Vec<u8>, Vec<u32>) {
    let n = icons.len();
    let root_off = 0usize;
    let l2_icons_off = root_off + 16 + 2 * 8;
    let l2_group_off = l2_icons_off + 16 + n * 8;
    let l3_off = l2_group_off + 16 + 8;
    let l3_icons_off = l3_off;
    let l3_group_off = l3_icons_off + n * 24;
    let data_entries_off = l3_group_off + 24;
    let raw_off = data_entries_off + (n + 1) * 16;

    let mut group = Vec::with_capacity(6 + n * 14);
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(n as u16).to_le_bytes());
    for (i, icon) in icons.iter().enumerate() {
        group.push(icon.width);
        group.push(icon.height);
        group.push(0);
        group.push(0);
        group.extend_from_slice(&icon.planes.to_le_bytes());
        group.extend_from_slice(&icon.bit_count.to_le_bytes());
        group.extend_from_slice(&(icon.blob.len() as u32).to_le_bytes());
        group.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }

    let mut out = vec![0u8; raw_off];
    let dir = |buf: &mut Vec<u8>, off: usize, ids: &[u32]| {
        let count = ids.len() as u16;
        buf[off + 14..off + 16].copy_from_slice(&count.to_le_bytes());
    };
    let entry = |buf: &mut Vec<u8>, off: usize, id: u32, target: u32| {
        buf[off..off + 4].copy_from_slice(&id.to_le_bytes());
        buf[off + 4..off + 8].copy_from_slice(&target.to_le_bytes());
    };

    dir(&mut out, root_off, &[RT_ICON, RT_GROUP_ICON]);
    entry(&mut out, root_off + 16, RT_ICON, SUBDIR_FLAG | l2_icons_off as u32);
    entry(&mut out, root_off + 24, RT_GROUP_ICON, SUBDIR_FLAG | l2_group_off as u32);

    let icon_ids: Vec<u32> = (1..=n as u32).collect();
    dir(&mut out, l2_icons_off, &icon_ids);
    for i in 0..n {
        entry(&mut out, l2_icons_off + 16 + i * 8, (i + 1) as u32, SUBDIR_FLAG | (l3_icons_off + i * 24) as u32);
    }
    dir(&mut out, l2_group_off, &[1]);
    entry(&mut out, l2_group_off + 16, 1, SUBDIR_FLAG | l3_group_off as u32);
    for i in 0..=n {
        dir(&mut out, l3_off + i * 24, &[LANG_EN_US]);
        let data_entry_index = if i < n { i } else { n };
        entry(&mut out, l3_off + i * 24 + 16, LANG_EN_US, (data_entries_off + data_entry_index * 16) as u32);
    }

    let mut cursor = raw_off;
    let mut relocs = Vec::with_capacity(n + 1);
    for (i, icon) in icons.iter().enumerate() {
        let off = data_entries_off + i * 16;
        out[off..off + 4].copy_from_slice(&(cursor as u32).to_le_bytes());
        out[off + 4..off + 8].copy_from_slice(&(icon.blob.len() as u32).to_le_bytes());
        relocs.push(off as u32);
        out.extend_from_slice(&icon.blob);
        cursor = out.len();
    }
    let group_off = data_entries_off + n * 16;
    out[group_off..group_off + 4].copy_from_slice(&(cursor as u32).to_le_bytes());
    out[group_off + 4..group_off + 8].copy_from_slice(&(group.len() as u32).to_le_bytes());
    relocs.push(group_off as u32);
    out.extend_from_slice(&group);
    (out, relocs)
}

fn build_coff(rsrc: &[u8], relocs: &[u32]) -> Vec<u8> {
    let raw_len = rsrc.len();
    let rel_len = relocs.len() * 10;
    let ptr_raw = 60usize;
    let ptr_reloc = ptr_raw + raw_len;
    let ptr_symtab = ptr_reloc + rel_len;
    let mut out = Vec::with_capacity(ptr_symtab + 18 + 4);

    // COFF 文件头（20 字节）
    out.extend_from_slice(&0x8664u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(ptr_symtab as u32).to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    // 段头（40 字节）：Name, VirtualSize, VirtualAddress, SizeOfRawData, PointerToRawData,
    // PointerToRelocations, PointerToLinenumbers, NumberOfRelocations, NumberOfLinenumbers, Characteristics
    out.extend_from_slice(b".rsrc\0\0\0");
    out.extend_from_slice(&(raw_len as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(raw_len as u32).to_le_bytes());
    out.extend_from_slice(&(ptr_raw as u32).to_le_bytes());
    out.extend_from_slice(&(ptr_reloc as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(relocs.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&RSRC_CHARACTERISTICS.to_le_bytes());
    out.extend_from_slice(rsrc);

    for &off in relocs {
        out.extend_from_slice(&off.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // 符号 0：.rsrc 段
        out.extend_from_slice(&REL_ADDR32NB.to_le_bytes());
    }
    // 符号表：1 个段符号 ".rsrc"，随后是 4 字节空字符串表
    out.extend_from_slice(b".rsrc\0\0\0");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&1i16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.push(3); // IMAGE_SYM_CLASS_STATIC
    out.push(0);
    out.extend_from_slice(&4u32.to_le_bytes());
    out
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = fs::read(manifest.join("assets/icon.ico")).expect("assets/icon.ico 缺失，请先运行 python tools/make_assets.py");
    let icons = parse_ico(&ico);
    let (rsrc, relocs) = build_rsrc(&icons);
    let obj = build_coff(&rsrc, &relocs);
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let obj_path = out_dir.join("filepulse_icon.rsrc.o");
    fs::write(&obj_path, obj).expect("写入资源目标文件失败");
    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
}
