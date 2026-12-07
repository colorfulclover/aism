//! Safe writes, backups and restores for aism (AI Session Manager).
//!
//! This crate is the only path through which aism writes to a tool's data
//! (ADR-0018, ADR-0019). It knows nothing about any tool's file format.

mod backup;
mod error;
mod manifest;
mod paths;
mod restore;
mod root;
mod util;
mod writer;

pub use backup::{BackupId, BackupMeta, BackupStore, BackupSummary, VerifyReport};
pub use error::{Error, Result};
pub use manifest::{ImportEntry, ImportedFile, Manifest, ManifestFile, Reason};
pub use paths::data_dir;
pub use restore::{RestoreOptions, RestoreReport};
pub use root::Root;
pub use util::sha256_hex;
pub use writer::{WriteReport, replace, write_new};
