use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

// Each Windows profile has a single owner. Atomic request files keep simultaneous
// Explorer launches independent without opening a network listener.
pub struct Instance {
    _lock: File,
    dir: PathBuf,
    last: Instant,
}
impl Instance {
    pub fn claim(profile: &Path, paths: &[PathBuf]) -> io::Result<Option<Self>> {
        let dir = profile.join("open-requests");
        fs::create_dir_all(&dir)?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(profile.join("player.lock"))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(Self {
                _lock: lock,
                dir,
                last: Instant::now(),
            })),
            Err(std::fs::TryLockError::WouldBlock) => {
                let tmp = dir.join(format!("{:032x}.tmp", rand::random::<u128>()));
                fs::write(&tmp, serde_json::to_vec(paths)?)?;
                fs::rename(&tmp, tmp.with_extension("json"))?;
                Ok(None)
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }
    pub fn poll(&mut self) -> Option<Vec<PathBuf>> {
        if self.last.elapsed() < Duration::from_millis(250) {
            return None;
        }
        self.last = Instant::now();
        let mut result = None;
        for item in fs::read_dir(&self.dir).ok()?.flatten() {
            let path = item.path();
            if path.extension().is_none_or(|v| v != "json")
                || !item.file_type().is_ok_and(|f| f.is_file())
            {
                continue;
            }
            if let Ok(bytes) = fs::read(&path) {
                if let Ok(mut paths) = serde_json::from_slice::<Vec<PathBuf>>(&bytes) {
                    result.get_or_insert_with(Vec::new).append(&mut paths);
                }
                let _ = fs::remove_file(path);
            }
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forwards_files() {
        let profile = std::env::temp_dir().join(format!("mando-profile-{}", rand::random::<u64>()));
        let mut owner = Instance::claim(&profile, &[]).unwrap().unwrap();
        let files = vec![PathBuf::from("my song.mp3")];
        assert!(Instance::claim(&profile, &files).unwrap().is_none());
        owner.last -= Duration::from_secs(1);
        assert_eq!(owner.poll(), Some(files));
        drop(owner);
        fs::remove_dir_all(profile).unwrap();
    }
}
