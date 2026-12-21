use std::io::{self, Write};
use std::path::Path;
use tempfile::NamedTempFile;

const PREFIX: &str = "run-secret-";

pub fn save(dir: &Path, value: &str) -> io::Result<NamedTempFile> {
    let mut file = tempfile::Builder::new()
        .prefix(PREFIX)
        .rand_bytes(24)
        .tempfile_in(dir)?;
    file.write_all(value.as_bytes())?;
    Ok(file)
}

// A crash can skip the normal end-of-run cleanup.
pub fn cleanup(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name
            .strip_prefix(PREFIX)
            .is_some_and(|id| id.len() == 24 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_bytes_and_cleanup_after_a_crash() {
        let dir = tempfile::tempdir().unwrap();
        let file = save(dir.path(), " test-only ").unwrap();
        let path = file.path().to_owned();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), " test-only ");
        drop(file);
        assert!(!path.exists());
        let (_, path) = save(dir.path(), "test").unwrap().keep().unwrap();
        let other = dir.path().join("run-secret-notes");
        std::fs::write(&other, "").unwrap();
        cleanup(dir.path());
        assert!(!path.exists());
        assert!(other.exists());
    }
}
