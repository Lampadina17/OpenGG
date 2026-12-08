use opengg::fs_utils::{secure_open, secure_write, secure_write_async};
use std::fs::{self, OpenOptions};
use tempfile::tempdir;

#[test]
fn secure_write_creates_and_truncates_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("file.bin");
    secure_write(&path, b"long content").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"long content");
    secure_write(&path, b"\0x").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"\0x");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
}

#[tokio::test]
async fn async_write_creates_and_truncates_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("file.bin");
    secure_write_async(path.clone(), b"long content").await.unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"long content");
    secure_write_async(path.clone(), b"").await.unwrap();
    assert!(fs::read(&path).unwrap().is_empty());
}

#[tokio::test]
async fn writes_propagate_filesystem_errors() {
    let dir = tempdir().unwrap();
    let missing_parent = dir.path().join("missing/file.txt");
    for path in [missing_parent, dir.path().to_path_buf()] {
        assert!(secure_write(&path, "content").is_err());
        assert!(secure_write_async(path, "content").await.is_err());
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn secure_open_honors_read_only_options() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("file.txt");
    fs::write(&path, "keep").unwrap();
    let mut options = OpenOptions::new();
    options.read(true);
    let file = secure_open(&path, &options).unwrap();
    assert_eq!(file.metadata().unwrap().len(), 4);
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep");
    assert!(secure_open(dir.path().join("missing"), &options).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn writes_refuse_existing_and_dangling_symlinks() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().unwrap();
    let target = dir.path().join("target.txt");
    fs::write(&target, "keep").unwrap();
    for (name, destination) in [("existing", target.clone()), ("dangling", dir.path().join("absent"))] {
        let link = dir.path().join(name);
        symlink(&destination, &link).unwrap();
        let error = secure_write(&link, "overwrite").unwrap_err();
        assert!(error.to_string().contains("symlink"));
        let error = secure_write_async(link.clone(), "overwrite").await.unwrap_err();
        assert!(error.to_string().contains("symlink"));
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    }
    assert_eq!(fs::read_to_string(target).unwrap(), "keep");
    assert!(!dir.path().join("absent").exists());
}
