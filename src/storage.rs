//! Where files live, and how they are written safely.

use std::io::Write;
use std::path::{Path, PathBuf};

fn xdg(var: &str, fallback: &str) -> PathBuf {
    let base = std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = || std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback));
    base.or_else(home).unwrap_or_else(|| PathBuf::from(".")).join("calcpad")
}

/// The folders Calcpad reads and writes.
#[derive(Clone)]
pub struct Dirs {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
}

impl Dirs {
    pub fn from_env() -> Self {
        Dirs {
            data: xdg("XDG_DATA_HOME", ".local/share"),
            config: xdg("XDG_CONFIG_HOME", ".config"),
            cache: xdg("XDG_CACHE_HOME", ".cache"),
        }
    }

    pub fn plugins(&self) -> PathBuf {
        self.config.join("plugins")
    }
}

/// Replaces a file in one step, so a crash never leaves it half written.
pub fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    // Write through symlinks, which are common for config files.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let write = || {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(contents.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, &path)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}
