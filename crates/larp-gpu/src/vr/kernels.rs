//! Compute shaders FXC needs seconds for, compiled once and kept on disk between runs.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::core::{PCSTR, s};

/// Whether `LARP_TEST_<NAME>_HLSL` names a changed source to try, without building anew.
const TRIES: bool = cfg!(any(test, feature = "lab"));

/// The kernels of one source file. [`Kernels::prewarm`] gets them ready on background threads at
/// device start. After the first run they come from disk, keyed by the source and its entries, so
/// whoever needs them only creates pipelines.
pub(super) struct Kernels<const N: usize> {
    name: &'static str,
    source: &'static str,
    entries: [&'static str; N],
    made: OnceLock<Result<[Vec<u8>; N], String>>,
}

impl<const N: usize> Kernels<N> {
    pub(super) const fn new(name: &'static str, source: &'static str, entries: [&'static str; N]) -> Self {
        Self { name, source, entries, made: OnceLock::new() }
    }

    /// The bytecode in the order of the entries. Waits for a compile that is under way.
    pub(super) fn bytecode(&self) -> Result<&[Vec<u8>; N], String> {
        self.made
            .get_or_init(|| {
                let t = std::time::Instant::now();
                let path = self.path();
                if let Some(blobs) = path.as_deref().and_then(load) {
                    crate::vr::log_msg(&format!("vr: {} shaders loaded from cache", self.name));
                    return Ok(blobs);
                }
                let blobs = self.compile()?;
                crate::vr::log_msg(&format!("vr: {} shaders compiled in {} ms", self.name, t.elapsed().as_millis()));
                if let Some(path) = path {
                    self.store(&path, &blobs);
                }
                Ok(blobs)
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    pub(super) fn prewarm(&'static self) {
        let _ = std::thread::Builder::new()
            .name(format!("larp-{}-shaders", self.name.to_lowercase()))
            .spawn(|| {
                let _ = self.bytecode();
            });
    }

    /// The driver took no pipeline of these: the next start compiles them again.
    pub(super) fn refused(&self) {
        if let Some(path) = self.path() {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Every kernel on a thread of its own. Its source knows which one it is for: `FOR_` and its name.
    fn compile(&self) -> Result<[Vec<u8>; N], String> {
        let mut out = [const { Vec::new() }; N];
        let tried = std::env::var(format!("LARP_TEST_{}_HLSL", self.name.to_uppercase())).ok().filter(|_| TRIES);
        let tried = tried.map(|path| std::fs::read_to_string(path).unwrap());
        let source = tried.as_deref().unwrap_or(self.source);
        std::thread::scope(|scope| {
            let jobs = self.entries.map(|name| {
                scope.spawn(move || {
                    let entry = std::ffi::CString::new(name).unwrap();
                    crate::host::compile(&format!("#define FOR_{name}\n#line 1\n{source}"), PCSTR(entry.as_ptr().cast()), s!("cs_5_1"))
                        .map_err(|e| format!("{} shader {name}: {e}", self.name))
                })
            });
            for (slot, job) in out.iter_mut().zip(jobs) {
                *slot = job.join().map_err(|_| format!("{} shader compiler panicked", self.name))??;
            }
            Ok(out)
        })
    }

    fn prefix(&self) -> String {
        format!("{}-", self.name.to_lowercase())
    }

    fn path(&self) -> Option<PathBuf> {
        use std::hash::{Hash, Hasher};
        // These leave the player's cache alone.
        if TRIES {
            return None;
        }
        let mut h = std::hash::DefaultHasher::new();
        // The last part is for what `store` writes and how `compile` is called.
        (self.source, self.entries, "cs_5_1", 2).hash(&mut h);
        let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("larp").join("cache");
        Some(dir.join(format!("{}{:016x}.bin", self.prefix(), h.finish())))
    }

    fn store(&self, path: &Path, blobs: &[Vec<u8>; N]) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
            // Drop bytecode of older shader versions.
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with(&self.prefix()) && e.path() != path {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let mut body = Vec::new();
        for b in blobs {
            body.extend_from_slice(&(b.len() as u32).to_le_bytes());
            body.extend_from_slice(b);
        }
        let mut out = blake3::hash(&body).as_bytes().to_vec();
        out.append(&mut body);
        let tmp = path.with_extension("tmp");
        if let Err(e) = std::fs::write(&tmp, &out).and_then(|()| std::fs::rename(&tmp, path)) {
            crate::vr::log_msg(&format!("vr: {} shaders not kept, the next start compiles them again: {e}", self.name));
        }
    }
}

/// What `store` wrote. None for a damaged file, which is then made again.
fn load<const N: usize>(path: &Path) -> Option<[Vec<u8>; N]> {
    let bytes = std::fs::read(path).ok()?;
    let (sum, mut rest) = bytes.split_at_checked(blake3::OUT_LEN)?;
    if blake3::hash(rest).as_bytes().as_slice() != sum {
        return None;
    }
    let mut out = [const { Vec::new() }; N];
    for slot in &mut out {
        let (n, tail) = rest.split_first_chunk()?;
        let (blob, tail) = tail.split_at_checked(u32::from_le_bytes(*n) as usize)?;
        *slot = blob.to_vec();
        rest = tail;
    }
    (rest.is_empty() && out.iter().all(|b| !b.is_empty())).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytecode_survives_the_disk_and_damage_is_noticed() {
        let dir = std::env::temp_dir().join(format!("larp-kernels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let set: Kernels<2> = Kernels::new("Sample", "", ["A", "B"]);
        let (path, old, other) = (dir.join("sample-2.bin"), dir.join("sample-1.bin"), dir.join("else-1.bin"));
        std::fs::write(&old, b"old").unwrap();
        std::fs::write(&other, b"else").unwrap();
        let blobs = [vec![1u8, 2, 3], vec![4u8; 5000]];
        set.store(&path, &blobs);
        assert_eq!(load(&path), Some(blobs));
        assert_eq!(load::<3>(&path), None, "written for another number of kernels");
        assert!(!old.exists() && other.exists(), "only older versions of its own go");
        let mut bytes = std::fs::read(&path).unwrap();
        for damaged in [&bytes[..bytes.len() - 1], &bytes[..10], &[]] {
            std::fs::write(&path, damaged).unwrap();
            assert_eq!(load::<2>(&path), None);
        }
        bytes[40] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(load::<2>(&path), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
