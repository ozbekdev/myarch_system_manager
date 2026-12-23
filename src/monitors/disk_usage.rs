use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::models::FolderUsage;

const SKIP_PREFIXES: &[&str] = &["/proc", "/sys", "/dev", "/run"];

pub fn scan_directory_children(dir: &Path) -> Vec<FolderUsage> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let root_dev = fs::symlink_metadata(dir).map(|m| m.dev()).ok();
    let mut seen_inodes = HashSet::new();
    let mut items = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let path_str = path.to_string_lossy();
        if SKIP_PREFIXES.iter().any(|p| path_str == *p) {
            continue;
        }

        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }

        let is_dir = meta.is_dir();
        if let Some(rdev) = root_dev {
            if is_dir && meta.dev() != rdev {
                // Skip crossing into other mounted filesystems (e.g. /home when scanning /)
                continue;
            }
        }

        let bytes = if is_dir {
            dir_disk_size(&path, root_dev, &mut seen_inodes)
        } else {
            disk_bytes(&meta, &mut seen_inodes)
        };

        let name = entry.file_name().to_string_lossy().into_owned();
        items.push(FolderUsage {
            path,
            name,
            bytes,
            is_dir,
        });
    }

    items.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    items
}

fn disk_bytes(meta: &fs::Metadata, seen_inodes: &mut HashSet<(u64, u64)>) -> u64 {
    let key = (meta.dev(), meta.ino());
    if meta.nlink() > 1 && !seen_inodes.insert(key) {
        return 0;
    }
    meta.blocks().saturating_mul(512)
}

fn dir_disk_size(
    dir: &Path,
    root_dev: Option<u64>,
    seen_inodes: &mut HashSet<(u64, u64)>,
) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];

    while let Some(curr) = stack.pop() {
        let Ok(entries) = fs::read_dir(&curr) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let p_str = p.to_string_lossy();
            if SKIP_PREFIXES.iter().any(|skip| p_str == *skip) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if let Some(rdev) = root_dev {
                    if meta.dev() != rdev {
                        continue;
                    }
                }
                stack.push(p);
            } else {
                total = total.saturating_add(disk_bytes(&meta, seen_inodes));
            }
        }
    }

    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_scan_directory_children() {
        let base = std::env::temp_dir().join(format!("sysmgr_du_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let sub_big = base.join("big_dir");
        let sub_small = base.join("small_dir");
        fs::create_dir_all(&sub_big).unwrap();
        fs::create_dir_all(&sub_small).unwrap();

        let mut f1 = fs::File::create(sub_big.join("data.bin")).unwrap();
        f1.write_all(&vec![0u8; 32 * 1024]).unwrap();

        let mut f2 = fs::File::create(sub_small.join("tiny.txt")).unwrap();
        f2.write_all(b"hi").unwrap();

        let items = scan_directory_children(&base);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "big_dir");
        assert!(items[0].bytes >= items[1].bytes);

        let _ = fs::remove_dir_all(&base);
    }
}
