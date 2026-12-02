use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail};

const LIVE_LABEL_DEV: &str = "/dev/disk/by-label/CRABROUTER_LIVE";

/// Validates a target disk path before destructive partitioning:
/// - must canonicalize to an existing block device (`S_ISBLK`)
/// - `lsblk` must succeed and report `TYPE == "disk"`
/// - no partitions/filesystems mounted, no active swap, no dm/LVM/LUKS holders
/// - must not be the backing disk of `/` or `CRABROUTER_LIVE`
pub(crate) fn ensure_target_safe_to_wipe(target: &Path) -> anyhow::Result<PathBuf> {
    let canonical = fs::canonicalize(target)
        .with_context(|| format!("failed to canonicalize target {}", target.display()))?;
    let meta = fs::metadata(&canonical)
        .with_context(|| format!("failed to stat target {}", canonical.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if !meta.file_type().is_block_device() {
            bail!("target {} is not a block device", canonical.display());
        }
    }

    let type_out = Command::new("lsblk")
        .args(["-dn", "-o", "TYPE"])
        .arg(&canonical)
        .output()
        .context("failed to execute lsblk TYPE check (failing closed)")?;
    if !type_out.status.success() {
        bail!(
            "lsblk TYPE check failed on {}: {}",
            canonical.display(),
            String::from_utf8_lossy(&type_out.stderr).trim()
        );
    }
    let dev_type = String::from_utf8_lossy(&type_out.stdout).trim().to_string();
    if dev_type != "disk" {
        bail!(
            "refusing to wipe {}: expected whole disk (TYPE=disk), got TYPE='{dev_type}'",
            canonical.display()
        );
    }

    ensure_no_active_mounts_or_swap(&canonical)?;
    ensure_no_holders(&canonical)?;
    ensure_not_system_or_live_disk(&canonical)?;

    Ok(canonical)
}

fn ensure_no_active_mounts_or_swap(canonical: &Path) -> anyhow::Result<()> {
    let out = Command::new("lsblk")
        .args(["-nrpo", "MOUNTPOINTS,FSTYPE"])
        .arg(canonical)
        .output()
        .context("failed to execute lsblk mount check (failing closed)")?;
    if !out.status.success() {
        bail!(
            "lsblk mount check failed on {}: {}",
            canonical.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let first = parts.next().unwrap_or("");
        if let Some(second) = parts.next() {
            if !first.is_empty() && first != "-" {
                bail!(
                    "refusing to wipe {}: active mountpoint '{first}' detected",
                    canonical.display()
                );
            }
            if second.eq_ignore_ascii_case("swap") && is_swap_active(canonical) {
                bail!(
                    "refusing to wipe {}: active swap partition detected",
                    canonical.display()
                );
            }
        } else if first.starts_with('/') || first == "[SWAP]" {
            bail!(
                "refusing to wipe {}: active mount '{first}' detected",
                canonical.display()
            );
        }
    }
    Ok(())
}

fn is_swap_active(canonical: &Path) -> bool {
    let Ok(swaps) = fs::read_to_string("/proc/swaps") else {
        return false;
    };
    let dev_name = canonical.file_name().and_then(|s| s.to_str()).unwrap_or("");
    swaps
        .lines()
        .skip(1)
        .any(|line| !dev_name.is_empty() && line.contains(dev_name))
}

fn ensure_no_holders(canonical: &Path) -> anyhow::Result<()> {
    let Some(dev_name) = canonical.file_name().and_then(|s| s.to_str()) else {
        return Ok(());
    };
    let holders_dir = Path::new("/sys/block").join(dev_name).join("holders");
    if let Ok(mut entries) = fs::read_dir(&holders_dir)
        && entries.next().is_some()
    {
        bail!(
            "refusing to wipe {}: active device-mapper/LVM/LUKS holders exist",
            canonical.display()
        );
    }
    Ok(())
}

fn ensure_not_system_or_live_disk(canonical: &Path) -> anyhow::Result<()> {
    if let Ok(findmnt) = Command::new("findmnt")
        .args(["-no", "SOURCE", "/"])
        .output()
        && findmnt.status.success()
    {
        let root_src = String::from_utf8_lossy(&findmnt.stdout).trim().to_string();
        if !root_src.is_empty() && is_same_or_child_disk(Path::new(&root_src), canonical) {
            bail!(
                "refusing to wipe {}: contains active root filesystem ({root_src})",
                canonical.display()
            );
        }
    }
    let live_path = Path::new(LIVE_LABEL_DEV);
    if live_path.exists() && is_same_or_child_disk(live_path, canonical) {
        bail!(
            "refusing to wipe {}: target is the booted CRABROUTER_LIVE media",
            canonical.display()
        );
    }
    Ok(())
}

fn is_same_or_child_disk(dev_path: &Path, disk_canonical: &Path) -> bool {
    let Ok(resolved) = fs::canonicalize(dev_path) else {
        return false;
    };
    if resolved == disk_canonical {
        return true;
    }
    let Ok(out) = Command::new("lsblk")
        .args(["-dn", "-o", "PKNAME"])
        .arg(&resolved)
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let pkname = String::from_utf8_lossy(&out.stdout).trim().to_string();
    !pkname.is_empty() && Path::new("/dev").join(&pkname) == disk_canonical
}

/// Validates and normalizes an OTA/installer version string so it cannot traverse paths or break `+3-0`.
pub(crate) fn validate_version_label(raw: &str) -> anyhow::Result<String> {
    let clean = raw.trim().trim_start_matches('v');
    if clean.is_empty()
        || clean.len() > 64
        || clean == "."
        || clean == ".."
        || clean.contains("..")
        || !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_'))
    {
        bail!(
            "invalid installer version '{raw}': only ASCII alphanumeric, '.', and '_' are allowed"
        );
    }
    Ok(clean.to_string())
}

/// Updates the active slot-A GPT partition label to `crabrouter_root_<version>` so
/// `systemd-sysupdate` (`MatchPattern=crabrouter_root_@v`) tracks the installed version.
pub(crate) fn sync_root_partition_label(
    target: &Path,
    partn: Option<u32>,
    version: &str,
) -> anyhow::Result<()> {
    let Some(num) = partn else {
        return Ok(());
    };
    let clean = version.trim().trim_start_matches('v');
    let label = format!("crabrouter_root_{clean}");
    let status = Command::new("sfdisk")
        .args(["--part-label"])
        .arg(target)
        .arg(num.to_string())
        .arg(&label)
        .status()
        .context("failed to execute sfdisk --part-label")?;
    if !status.success() {
        bail!(
            "sfdisk --part-label {} {num} {label} failed ({status})",
            target.display()
        );
    }
    Ok(())
}
