use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crabrouter_model::RouterConfig;

use crate::{CoreError, Result};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct ConfigStore {
    config_path: PathBuf,
}

impl ConfigStore {
    pub fn new(config_path: impl Into<PathBuf>) -> Self {
        Self {
            config_path: config_path.into(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.config_path
    }

    pub fn load_or_init(&self) -> Result<RouterConfig> {
        if !self.config_path.exists() {
            let cfg = RouterConfig::default();
            self.save_atomic(&cfg)?;
            return Ok(cfg);
        }
        self.load_readonly()
    }

    pub fn load_readonly(&self) -> Result<RouterConfig> {
        let raw = fs::read_to_string(&self.config_path)?;
        let cfg: RouterConfig = toml::from_str(&raw).map_err(|e| CoreError::Toml(e.to_string()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn save_atomic(&self, cfg: &RouterConfig) -> Result<()> {
        cfg.validate()?;
        if let Some(parent) = self.config_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
        }
        let encoded = toml::to_string_pretty(cfg).map_err(|e| CoreError::Toml(e.to_string()))?;
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let fname = self
            .config_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("router.toml");
        let tmp_path = self
            .config_path
            .with_file_name(format!(".{fname}.{}.{seq}.tmp", std::process::id()));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp_path)?;
        file.write_all(encoded.as_bytes())?;
        file.sync_all()?;
        fs::rename(&tmp_path, &self.config_path)?;
        if let Some(parent) = self.config_path.parent()
            && !parent.as_os_str().is_empty()
            && let Ok(dir) = File::open(parent)
        {
            let _ = dir.sync_all();
        }
        Ok(())
    }
}
