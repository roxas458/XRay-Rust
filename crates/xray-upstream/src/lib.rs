#![forbid(unsafe_code)]
// Adapter to a user-installed XRF Tools binary. No external code is bundled.
use std::{path::Path, process::Command};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation { ArchiveInfo, ArchiveList, DdsInfo, OgfInfo, OmfInfo }

impl Operation {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "archive-info" => Self::ArchiveInfo,
            "archive-list" => Self::ArchiveList,
            "dds-info" => Self::DdsInfo,
            "ogf-info" => Self::OgfInfo,
            "omf-info" => Self::OmfInfo,
            _ => return None,
        })
    }
    pub fn args(self) -> &'static [&'static str] {
        match self {
            Self::ArchiveInfo => &["archive", "info"],
            Self::ArchiveList => &["archive", "list", "--files"],
            Self::DdsInfo => &["dds", "info"],
            Self::OgfInfo => &["ogf", "info"],
            Self::OmfInfo => &["omf", "info"],
        }
    }
}

/// Read-only tooling bridge; requires a trusted local executable supplied by the user.
/// No shell, no downloads, no automatic execution at startup.
pub fn inspect(executable: &Path, operation: Operation, input: &Path) -> Result<(), String> {
    let executable = executable.canonicalize().map_err(|e| e.to_string())?;
    if !executable.is_file() { return Err("XRF executable must be a regular file".into()); }
    let input = input.canonicalize().map_err(|e| e.to_string())?;
    if !input.is_file() && !(input.is_dir() && matches!(operation, Operation::ArchiveInfo | Operation::ArchiveList)) {
        return Err("invalid input for operation".into());
    }
    let status = Command::new(executable).args(operation.args()).arg(input)
        .status().map_err(|e| format!("XRF invocation failed: {e}"))?;
    if !status.success() { return Err(format!("XRF returned {status}")); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn mapping() { assert_eq!(Operation::parse("archive-list").unwrap().args(), &["archive","list","--files"]); }
    #[test] fn reject_write() { assert_eq!(Operation::parse("archive-unpack"), None); }
    #[test] fn model_operations() {
        assert_eq!(Operation::parse("ogf-info").unwrap().args(), &["ogf","info"]);
        assert_eq!(Operation::parse("omf-info").unwrap().args(), &["omf","info"]);
    }
}

#[cfg(feature = "native-xrf")]
pub mod native;
