use rustix::fs::{openat, Mode, OFlags, CWD};
use std::{
    fs::File,
    io,
    path::{Component, Path},
};

// Walk descriptors, never reopen a checked pathname. Parent directory swaps
// cannot redirect an already-open descriptor to an outside symlink target.
pub(crate) fn open_regular_beneath(root: &Path, relative: &Path) -> io::Result<File> {
    let parts: Vec<_> = relative.components().collect();
    if parts.is_empty() || parts.iter().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsafe relative path",
        ));
    }
    let mut directory = openat(
        CWD,
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    for (index, part) in parts.iter().enumerate() {
        let Component::Normal(name) = part else {
            unreachable!()
        };
        let final_part = index + 1 == parts.len();
        let flags = OFlags::RDONLY
            | OFlags::NOFOLLOW
            | OFlags::CLOEXEC
            | OFlags::NONBLOCK
            | if final_part {
                OFlags::empty()
            } else {
                OFlags::DIRECTORY
            };
        let next = openat(&directory, Path::new(name), flags, Mode::empty())?;
        if final_part {
            let file = File::from(next);
            if !file.metadata()?.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "not a regular file",
                ));
            }
            return Ok(file);
        }
        directory = next;
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Read, os::unix::fs::symlink};

    #[test]
    fn rejects_traversal_and_symlinks_and_reads_the_opened_file_after_a_swap() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("checkpoints");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("valid"), "inside").unwrap();
        fs::write(dir.path().join("outside"), "outside").unwrap();
        symlink(dir.path().join("outside"), root.join("link")).unwrap();
        symlink(dir.path(), root.join("directory-link")).unwrap();
        for path in ["../outside", "link", "directory-link/outside", "/outside"] {
            assert!(
                open_regular_beneath(&root, Path::new(path)).is_err(),
                "accepted {path}"
            );
        }
        let mut opened = open_regular_beneath(&root, Path::new("valid")).unwrap();
        fs::rename(root.join("valid"), root.join("old")).unwrap();
        symlink(dir.path().join("outside"), root.join("valid")).unwrap();
        let mut text = String::new();
        opened.read_to_string(&mut text).unwrap();
        assert_eq!(text, "inside");
    }
}
