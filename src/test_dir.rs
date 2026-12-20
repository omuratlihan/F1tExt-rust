//! Test-only ownership of synthetic files. Never adopt an existing directory.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub struct TestDir(PathBuf);

impl TestDir {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self::reserve(&std::env::temp_dir(), &NEXT).expect("reserve isolated test directory")
    }

    fn candidate(parent: &Path, id: u64) -> PathBuf {
        parent.join(format!("f1t-test-{}-{id}", std::process::id()))
    }

    fn reserve(parent: &Path, next: &AtomicU64) -> io::Result<Self> {
        // The counter avoids contention. Only create_dir grants ownership,
        // including after PID reuse or a previous process crash.
        for _ in 0..256 {
            let path = Self::candidate(parent, next.fetch_add(1, Ordering::Relaxed));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl AsRef<Path> for TestDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0) {
            if std::thread::panicking() {
                eprintln!("test directory cleanup during unwind: {error}");
            } else {
                panic!("test directory cleanup failed: {error}");
            }
        }
    }
}

#[test]
fn equal_candidates_never_share_ownership_or_remove_other_fixtures() {
    use std::{collections::HashSet, sync::Barrier, thread};
    let parent = TestDir::new();
    let occupied = TestDir::candidate(parent.as_ref(), 0);
    let file = TestDir::candidate(parent.as_ref(), 1);
    fs::create_dir(&occupied).unwrap();
    fs::write(occupied.join("backup.json"), b"keep").unwrap();
    fs::write(&file, b"keep").unwrap();

    const COUNT: usize = 16;
    let barrier = Barrier::new(COUNT);
    let owners = thread::scope(|scope| {
        let handles: Vec<_> = (0..COUNT)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    // Deliberately give each caller the exact same candidates.
                    let dir = TestDir::reserve(parent.as_ref(), &AtomicU64::new(0)).unwrap();
                    fs::File::create_new(dir.join("backup.json")).unwrap();
                    dir
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    let paths: HashSet<_> = owners.iter().map(|dir| dir.0.clone()).collect();
    assert_eq!(paths.len(), COUNT);
    for dir in owners {
        let path = dir.0.clone();
        assert!(dir.join("backup.json").is_file());
        drop(dir);
        assert!(!path.exists());
    }
    assert_eq!(fs::read(occupied.join("backup.json")).unwrap(), b"keep");
    assert_eq!(fs::read(&file).unwrap(), b"keep");
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 2);
    println!("equal candidate sequence: {COUNT} exclusive owners, both sentinels preserved");
}
