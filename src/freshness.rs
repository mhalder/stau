//! Setup hook freshness: records a content fingerprint of a package's
//! `setup.sh` each time the setup script actually runs successfully, and
//! reports whether the hook on disk still matches the one that last ran.
//!
//! The state is machine-local and lives at
//! `$XDG_STATE_HOME/stau/setup-freshness.toml` (`dirs::state_dir()`), keyed by
//! the canonical package directory and canonical target directory, so two
//! package sources or two targets never share a baseline. Paths are encoded as
//! hexadecimal bytes, not lossy display strings. Only the fingerprint and
//! identity metadata are stored — never hook content, environment values, or
//! credentials.
//!
//! Limits, inherent to path-based hook execution:
//!
//! - Only `setup.sh` itself is fingerprinted. Helpers the hook sources,
//!   external dependencies, the environment, and application config the hook
//!   loads are not detected.
//! - A readable pre-run observation is required. Its bytes and file metadata
//!   must match a post-run observation, and the canonical package and target
//!   identities must be unchanged, or the previous baseline is kept.
//! - These observations are not an exact snapshot of what the kernel executed.
//!   The path can change between observation and spawn, and a change that is
//!   hidden from both observations (including sufficiently restored metadata)
//!   cannot be detected.
//! - Concurrent stau processes recording at the same time are last-writer
//!   wins; the atomic rename keeps the file from ever being observed
//!   half-written.

use crate::config::Config;
use crate::fsutil;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Whether a package's setup hook matches the one that last ran successfully.
///
/// This is orthogonal to link health: a package can be fully `installed` and
/// its hook `changed`, and a `hook_only` package still reports freshness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupFreshness {
    /// A baseline exists and equals the current `setup.sh` bytes.
    Current,
    /// A baseline exists but differs from the current `setup.sh` bytes.
    Changed,
    /// A setup hook exists but no usable baseline is recorded — an old
    /// installation, a skipped or failed run, or unreadable state.
    Unknown,
    /// The package has no setup hook.
    NotApplicable,
}

impl SetupFreshness {
    pub fn as_str(self) -> &'static str {
        match self {
            SetupFreshness::Current => "current",
            SetupFreshness::Changed => "changed",
            SetupFreshness::Unknown => "unknown",
            SetupFreshness::NotApplicable => "not_applicable",
        }
    }
}

/// One recorded baseline.
#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    package_dir: String,
    target: String,
    fingerprint: String,
}

/// The state file's document.
#[derive(Debug, Serialize, Deserialize, Default)]
struct StateFile {
    #[serde(default)]
    entries: Vec<Entry>,
}

/// The baselines loaded for one command run, so a corrupt state file is
/// reported once per run rather than once per package.
#[derive(Debug, Default)]
pub struct Entries(Vec<Entry>);

/// Metadata that can detect replacement or an in-place ABA change even when
/// the bytes are identical. Access time is deliberately excluded.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileVersion {
    device: u64,
    inode: u64,
    size: u64,
    mtime: i64,
    mtime_nsec: i64,
    ctime: i64,
    ctime_nsec: i64,
}

impl FileVersion {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            size: metadata.size(),
            mtime: metadata.mtime(),
            mtime_nsec: metadata.mtime_nsec(),
            ctime: metadata.ctime(),
            ctime_nsec: metadata.ctime_nsec(),
        }
    }
}

/// A conservative observation of a hook's bytes and file version.
#[derive(Debug)]
struct HookObservation {
    fingerprint: String,
    version: FileVersion,
}

/// Everything that must be captured before spawning a hook and verified after
/// it succeeds. Construction fails if any part cannot be observed exactly.
#[derive(Debug)]
pub struct ExecutionObservation {
    package_dir: String,
    target: String,
    hook: HookObservation,
}

/// The path of the freshness state file, or `None` when the state directory
/// cannot be determined.
fn state_file() -> Option<PathBuf> {
    dirs::state_dir().map(|dir| dir.join("stau").join("setup-freshness.toml"))
}

/// Lowercase hexadecimal for arbitrary Linux path bytes.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(HEX[usize::from(byte >> 4)] as char);
        encoded.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    encoded
}

/// The lossless identity of an existing path. There is deliberately no
/// absolute-path or display-string fallback: unresolved identity is unknown.
fn identity_path(path: &Path) -> io::Result<String> {
    fs::canonicalize(path).map(|resolved| hex_encode(resolved.as_os_str().as_bytes()))
}

fn is_lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_identity(value: &str) -> bool {
    !value.is_empty() && value.len().is_multiple_of(2) && is_lower_hex(value)
}

fn valid_fingerprint(value: &str) -> bool {
    value.len() == 16 && is_lower_hex(value)
}

/// Parses and validates all fields needed for comparison. One malformed entry
/// makes the document unusable rather than risking a false current/changed.
fn parse_state(contents: &str) -> Result<StateFile, String> {
    let state = toml::from_str::<StateFile>(contents).map_err(|e| e.to_string())?;
    for (index, entry) in state.entries.iter().enumerate() {
        if !valid_identity(&entry.package_dir) {
            return Err(format!(
                "entry {} has a malformed package_dir identity",
                index + 1
            ));
        }
        if !valid_identity(&entry.target) {
            return Err(format!(
                "entry {} has a malformed target identity",
                index + 1
            ));
        }
        if !valid_fingerprint(&entry.fingerprint) {
            return Err(format!("entry {} has a malformed fingerprint", index + 1));
        }
    }
    Ok(state)
}

/// FNV-1a 64-bit hash of `bytes`, hex encoded.
///
/// A stable, dependency-free content fingerprint: its purpose is change
/// detection for a small file, not security, so collision resistance beyond
/// accidental edits is not required.
fn fingerprint_bytes(bytes: &[u8]) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = OFFSET;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:016x}")
}

/// The content fingerprint of the file at `path`.
fn fingerprint(path: &Path) -> io::Result<String> {
    Ok(fingerprint_bytes(&fs::read(path)?))
}

/// Reads a hook through one file handle and rejects a file that changed while
/// it was being read.
fn observe_hook(path: &Path) -> io::Result<HookObservation> {
    let mut file = File::open(path)?;
    let before = FileVersion::of(&file.metadata()?);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let after = FileVersion::of(&file.metadata()?);
    if before != after || bytes.len() as u64 != after.size {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "hook changed while it was being read",
        ));
    }
    Ok(HookObservation {
        fingerprint: fingerprint_bytes(&bytes),
        version: after,
    })
}

/// Captures the source/target identities and hook version before execution.
pub fn observe_execution(
    config: &Config,
    package: &str,
    target_dir: &Path,
    setup_script: &Path,
) -> io::Result<ExecutionObservation> {
    Ok(ExecutionObservation {
        package_dir: identity_path(&config.get_package_dir(package))?,
        target: identity_path(target_dir)?,
        hook: observe_hook(setup_script)?,
    })
}

/// Loads the recorded baselines. A missing file yields none; a corrupt or
/// unreadable file warns and yields none, so freshness reports `unknown`
/// rather than `current`. Never creates anything.
pub fn load() -> Entries {
    let Some(path) = state_file() else {
        return Entries::default();
    };
    match fs::read_to_string(&path) {
        Ok(contents) => match parse_state(&contents) {
            Ok(state) => Entries(state.entries),
            Err(e) => {
                eprintln!(
                    "Warning: cannot parse setup freshness state {}: {e}; reporting setup freshness as unknown",
                    path.display()
                );
                Entries::default()
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => Entries::default(),
        Err(e) => {
            eprintln!(
                "Warning: cannot read setup freshness state {}: {e}; reporting setup freshness as unknown",
                path.display()
            );
            Entries::default()
        }
    }
}

/// Reports the freshness of `package`'s setup hook against loaded `entries`.
///
/// Read-only: it never runs the hook and never creates state.
pub fn freshness(
    config: &Config,
    package: &str,
    target_dir: &Path,
    entries: &Entries,
) -> SetupFreshness {
    let Some(setup_script) = config.get_setup_script(package) else {
        return SetupFreshness::NotApplicable;
    };
    // A hook whose bytes or identity cannot be read cannot be compared:
    // unknown, never current.
    let Ok(current) = fingerprint(&setup_script) else {
        return SetupFreshness::Unknown;
    };
    let Ok(package_dir) = identity_path(&config.get_package_dir(package)) else {
        return SetupFreshness::Unknown;
    };
    let Ok(target) = identity_path(target_dir) else {
        return SetupFreshness::Unknown;
    };

    match entries
        .0
        .iter()
        .find(|entry| entry.package_dir == package_dir && entry.target == target)
    {
        Some(entry) if entry.fingerprint == current => SetupFreshness::Current,
        Some(_) => SetupFreshness::Changed,
        None => SetupFreshness::Unknown,
    }
}

/// Records the pre-observed hook after a successful run, only when the post-
/// run hook and both identities still match. Every bookkeeping problem warns
/// and preserves the previous state instead of changing the command's exit.
pub fn record(
    config: &Config,
    package: &str,
    target_dir: &Path,
    setup_script: &Path,
    before: &ExecutionObservation,
) {
    let Some(path) = state_file() else {
        eprintln!(
            "Warning: cannot determine the state directory; setup freshness for '{package}' was not recorded"
        );
        return;
    };

    let after = match observe_hook(setup_script) {
        Ok(observation) => observation,
        Err(e) => {
            eprintln!(
                "Warning: cannot observe setup freshness after {} ran: {e}; the previous setup freshness baseline was kept",
                setup_script.display()
            );
            return;
        }
    };
    if before.hook.fingerprint != after.fingerprint || before.hook.version != after.version {
        eprintln!(
            "Warning: {} changed or was replaced while the setup script ran; the previous setup freshness baseline was kept",
            setup_script.display()
        );
        return;
    }

    let package_dir = match identity_path(&config.get_package_dir(package)) {
        Ok(identity) => identity,
        Err(e) => {
            eprintln!(
                "Warning: cannot resolve the package identity after setup ran: {e}; the previous setup freshness baseline was kept"
            );
            return;
        }
    };
    let target = match identity_path(target_dir) {
        Ok(identity) => identity,
        Err(e) => {
            eprintln!(
                "Warning: cannot resolve the target identity after setup ran: {e}; the previous setup freshness baseline was kept"
            );
            return;
        }
    };
    if before.package_dir != package_dir || before.target != target {
        eprintln!(
            "Warning: the package or target identity changed while setup ran; the previous setup freshness baseline was kept"
        );
        return;
    }

    // Load-merge-write. A corrupt or unreadable file is preserved: replacing
    // it would silently discard every earlier baseline.
    let mut state = match fs::read_to_string(&path) {
        Ok(contents) => match parse_state(&contents) {
            Ok(parsed) => parsed,
            Err(e) => {
                eprintln!(
                    "Warning: cannot parse setup freshness state {}: {e}; the previous setup freshness baseline was kept",
                    path.display()
                );
                return;
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => StateFile::default(),
        Err(e) => {
            eprintln!(
                "Warning: cannot read setup freshness state {}: {e}; the previous setup freshness baseline was kept",
                path.display()
            );
            return;
        }
    };

    state
        .entries
        .retain(|entry| !(entry.package_dir == package_dir && entry.target == target));
    state.entries.push(Entry {
        package_dir,
        target,
        fingerprint: before.hook.fingerprint.clone(),
    });

    let serialized = match toml::to_string_pretty(&state) {
        Ok(serialized) => format!("{serialized}\n"),
        Err(e) => {
            eprintln!(
                "Warning: cannot serialize setup freshness state: {e}; setup freshness for '{package}' was not recorded"
            );
            return;
        }
    };
    if let Some(parent) = path.parent()
        && let Err(e) = fs::create_dir_all(parent)
    {
        eprintln!(
            "Warning: cannot create {}: {e}; setup freshness for '{package}' was not recorded",
            parent.display()
        );
        return;
    }
    if let Err(e) = fsutil::write_atomic(&path, serialized.as_bytes()) {
        eprintln!(
            "Warning: cannot record setup freshness for '{package}': {e}; the previous setup freshness baseline was kept"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    fn test_config(stau_dir: &Path) -> Config {
        Config {
            stau_dir: stau_dir.to_path_buf(),
            default_target: stau_dir.join("home"),
        }
    }

    fn record_success(config: &Config, package: &str, target_dir: &Path, setup: &Path) {
        let before = observe_execution(config, package, target_dir, setup).unwrap();
        record(config, package, target_dir, setup, &before);
    }

    #[test]
    fn test_fingerprint_known_vectors() {
        // FNV-1a 64-bit reference values.
        assert_eq!(fingerprint_bytes(b""), "cbf29ce484222325");
        assert_eq!(fingerprint_bytes(b"a"), "af63dc4c8601ec8c");
        assert_eq!(fingerprint_bytes(b"foobar"), "85944171f73967e8");
    }

    #[test]
    fn test_fingerprint_reads_the_file() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("setup.sh");
        fs::write(&path, "foobar").unwrap();
        assert_eq!(fingerprint(&path).unwrap(), "85944171f73967e8");
        fs::remove_file(&path).unwrap();
        assert!(fingerprint(&path).is_err());
    }

    #[test]
    fn test_state_validation_rejects_malformed_fields() {
        let valid = Entry {
            package_dir: hex_encode(b"/repo/vim"),
            target: hex_encode(b"/home"),
            fingerprint: fingerprint_bytes(b"hook"),
        };
        let contents = toml::to_string(&StateFile {
            entries: vec![valid],
        })
        .unwrap();
        assert!(parse_state(&contents).is_ok());

        for (field, replacement) in [
            ("package_dir", "zz"),
            ("target", "zz"),
            ("fingerprint", "gggggggggggggggg"),
        ] {
            let mut entry = Entry {
                package_dir: hex_encode(b"/repo/vim"),
                target: hex_encode(b"/home"),
                fingerprint: fingerprint_bytes(b"hook"),
            };
            match field {
                "package_dir" => entry.package_dir = replacement.to_string(),
                "target" => entry.target = replacement.to_string(),
                "fingerprint" => entry.fingerprint = replacement.to_string(),
                _ => unreachable!(),
            }
            let contents = toml::to_string(&StateFile {
                entries: vec![entry],
            })
            .unwrap();
            let error = parse_state(&contents).unwrap_err();
            assert!(error.contains(field), "error: {error}");
        }
    }

    #[test]
    fn test_observe_hook_rejects_bytes_inconsistent_with_metadata() {
        // procfs reports a regular file of size zero while yielding its actual
        // generated bytes. This deterministically exercises the length check
        // independently of the before/after metadata comparison.
        let path = Path::new("/proc/self/cmdline");
        let metadata = fs::metadata(path).unwrap();
        assert!(metadata.is_file());
        assert_eq!(metadata.size(), 0);
        assert!(!fs::read(path).unwrap().is_empty());

        let error = observe_hook(path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn test_freshness_values() {
        let tmp = TempDir::new().unwrap();
        let stau_dir = tmp.path().join("dotfiles");
        let target_dir = tmp.path().join("home");
        fs::create_dir(&stau_dir).unwrap();
        fs::create_dir(&target_dir).unwrap();
        let package_dir = stau_dir.join("vim");
        fs::create_dir(&package_dir).unwrap();

        let config = test_config(&stau_dir);
        let state_home = tmp.path().join("state");
        let state_path = state_home.join("stau").join("setup-freshness.toml");
        fs::create_dir_all(state_path.parent().unwrap()).unwrap();

        // No hook: not applicable.
        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            assert_eq!(
                freshness(&config, "vim", &target_dir, &load()),
                SetupFreshness::NotApplicable
            );
        });

        let setup = package_dir.join("setup.sh");
        fs::write(&setup, "#!/bin/bash\ntrue\n").unwrap();

        // Hook present, no state file: unknown, and nothing was created.
        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            assert_eq!(
                freshness(&config, "vim", &target_dir, &load()),
                SetupFreshness::Unknown
            );
        });
        assert!(!state_path.exists(), "load must never create state");

        // Recorded baseline equal to the bytes: current; edited bytes: changed.
        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            record_success(&config, "vim", &target_dir, &setup);
            assert_eq!(
                freshness(&config, "vim", &target_dir, &load()),
                SetupFreshness::Current
            );
            fs::write(&setup, "#!/bin/bash\nfalse\n").unwrap();
            assert_eq!(
                freshness(&config, "vim", &target_dir, &load()),
                SetupFreshness::Changed
            );
        });

        // A corrupt state file warns and reports unknown, never current.
        fs::write(&state_path, "not [ valid toml").unwrap();
        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            assert_eq!(
                freshness(&config, "vim", &target_dir, &load()),
                SetupFreshness::Unknown
            );
        });
    }

    #[test]
    fn test_record_replaces_the_entry_for_the_same_identity() {
        let tmp = TempDir::new().unwrap();
        let stau_dir = tmp.path().join("dotfiles");
        let target_dir = tmp.path().join("home");
        fs::create_dir(&stau_dir).unwrap();
        fs::create_dir(&target_dir).unwrap();
        let setup = stau_dir.join("vim").join("setup.sh");
        fs::create_dir_all(setup.parent().unwrap()).unwrap();
        fs::write(&setup, "#!/bin/bash\ntrue\n").unwrap();

        let config = test_config(&stau_dir);
        let state_home = tmp.path().join("state");
        let state_path = state_home.join("stau").join("setup-freshness.toml");

        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            record_success(&config, "vim", &target_dir, &setup);
            record_success(&config, "vim", &target_dir, &setup);
            let contents = fs::read_to_string(&state_path).unwrap();
            let state: StateFile = toml::from_str(&contents).unwrap();
            assert_eq!(state.entries.len(), 1, "contents: {contents}");
        });
    }

    #[test]
    fn test_record_keeps_the_baseline_when_the_hook_changed_during_the_run() {
        let tmp = TempDir::new().unwrap();
        let stau_dir = tmp.path().join("dotfiles");
        let target_dir = tmp.path().join("home");
        fs::create_dir(&stau_dir).unwrap();
        fs::create_dir(&target_dir).unwrap();
        let setup = stau_dir.join("vim").join("setup.sh");
        fs::create_dir_all(setup.parent().unwrap()).unwrap();
        fs::write(&setup, "#!/bin/bash\ntrue\n").unwrap();

        let config = test_config(&stau_dir);
        let state_home = tmp.path().join("state");
        let state_path = state_home.join("stau").join("setup-freshness.toml");
        fs::create_dir_all(state_path.parent().unwrap()).unwrap();
        fs::write(&setup, "#!/bin/bash\nold\n").unwrap();
        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            record_success(&config, "vim", &target_dir, &setup);
        });
        let baseline = fs::read_to_string(&state_path).unwrap();

        // The hook changed while it ran: `before` no longer matches the bytes
        // on disk, so the old baseline must survive untouched.
        let before =
            temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
                observe_execution(&config, "vim", &target_dir, &setup).unwrap()
            });
        fs::write(&setup, "#!/bin/bash\nnew\n").unwrap();
        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            record(&config, "vim", &target_dir, &setup, &before);
        });
        assert_eq!(fs::read_to_string(&state_path).unwrap(), baseline);
    }

    #[test]
    fn test_record_warns_when_the_state_is_unwritable() {
        let tmp = TempDir::new().unwrap();
        let stau_dir = tmp.path().join("dotfiles");
        let target_dir = tmp.path().join("home");
        fs::create_dir(&stau_dir).unwrap();
        fs::create_dir(&target_dir).unwrap();
        let setup = stau_dir.join("vim").join("setup.sh");
        fs::create_dir_all(setup.parent().unwrap()).unwrap();
        fs::write(&setup, "#!/bin/bash\ntrue\n").unwrap();

        let config = test_config(&stau_dir);
        let state_home = tmp.path().join("state");
        let state_dir = state_home.join("stau");
        fs::create_dir_all(&state_dir).unwrap();
        fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o555)).unwrap();

        if fs::write(state_dir.join("probe"), b"x").is_ok() {
            // Running as root, where permissions are not enforced.
            let _ = fs::remove_file(state_dir.join("probe"));
            fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }

        temp_env::with_var("XDG_STATE_HOME", Some(state_home.to_str().unwrap()), || {
            record_success(&config, "vim", &target_dir, &setup);
        });

        fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn test_identity_path_is_lossless_and_requires_an_existing_path() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let tmp = TempDir::new().unwrap();
        let fe = tmp
            .path()
            .join(PathBuf::from(OsString::from_vec(b"home-\xfe".to_vec())));
        let ff = tmp
            .path()
            .join(PathBuf::from(OsString::from_vec(b"home-\xff".to_vec())));
        fs::create_dir(&fe).unwrap();
        fs::create_dir(&ff).unwrap();

        assert_ne!(identity_path(&fe).unwrap(), identity_path(&ff).unwrap());
        assert!(identity_path(&tmp.path().join("missing")).is_err());
    }
}
