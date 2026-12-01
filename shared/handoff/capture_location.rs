//! Captures-only preference transaction. Never moves a bundle or changes active capture state.
use super::*;
use std::hash::{Hash, Hasher};
use std::os::unix::fs::OpenOptionsExt;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub saved_path: Option<String>,
    pub effective_path: String,
    pub display_path: String,
    pub custom: bool,
    pub source: &'static str,
    pub revision: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationFacts {
    pub saved: SavedValue,
    pub environment: EnvironmentValue,
    pub home_path: String,
    pub builtin_path: String,
    pub revision: String,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SavedValue {
    Absent,
    String { value: String },
    Null,
    Other,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentValue {
    pub present: bool,
    pub value: Option<String>,
}

const PREFERENCE: &str = "storage.capturesDir";

fn stored(raw: &serde_json::Value) -> Option<&serde_json::Value> {
    raw.pointer("/storage/capturesDir").or_else(|| raw.get("capturesDir"))
}

fn revision(raw: &serde_json::Value) -> String {
    // An opaque stale-edit fingerprint, not an authentication token.
    // DefaultHasher is available on both platforms without a crypto dependency.
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    let captures_dir = match stored(raw) {
        Some(value) => serde_json::json!({"present":true,"value":value}),
        None => serde_json::json!({"present":false,"value":null}),
    };
    serde_json::to_vec(&captures_dir).unwrap().hash(&mut hash);
    format!("{:016x}", hash.finish())
}

pub(crate) fn read_raw(path: &Path) -> Result<serde_json::Value> {
    use std::io::Read;
    let file = match fs::OpenOptions::new().read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(serde_json::json!({})),
        Err(e) => return Err(e.into()),
    };
    ensure!(file.metadata()?.is_file(), "invalid config");
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 1024 * 1024, "config too large");
    let raw: serde_json::Value = serde_json::from_slice(&bytes)?;
    ensure!(raw.is_object(), "invalid config");
    Ok(raw)
}

pub fn read_in(path: &Path) -> Result<Snapshot> {
    snapshot(&read_raw(path)?, std::env::var_os("APPARENT_CAPTURES_DIR").map(PathBuf::from))
}

pub(crate) fn effective_path_for_cli(raw: &serde_json::Value) -> (PathBuf, &'static str) {
    projected_path(raw, std::env::var_os("APPARENT_CAPTURES_DIR").map(PathBuf::from))
}

fn projected_path(raw: &serde_json::Value, environment: Option<PathBuf>) -> (PathBuf, &'static str) {
    let configured = stored(raw).and_then(serde_json::Value::as_str);
    resolve_captures_dir_with(configured, environment, |dir| {
        dir.ancestors().find_map(|ancestor| match fs::metadata(ancestor) {
            Ok(meta) => Some(meta.is_dir() && !meta.permissions().readonly()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => Some(false),
        }).unwrap_or(false)
    })
}

/// Facts only: TypeScript selects the Settings candidate and native code supplies
/// environment/home/default paths plus the owner-scoped CAS revision.
pub fn facts_in(path: &Path) -> Result<LocationFacts> {
    let raw = read_raw(path)?;
    let saved = match stored(&raw) {
        None => SavedValue::Absent,
        Some(serde_json::Value::String(value)) => SavedValue::String { value: value.clone() },
        Some(serde_json::Value::Null) => SavedValue::Null,
        Some(_) => SavedValue::Other,
    };
    let environment = match std::env::var_os("APPARENT_CAPTURES_DIR") {
        Some(value) => EnvironmentValue {
            present: true,
            value: Some(value.into_string().map_err(|_| anyhow::anyhow!("invalid environment path"))?),
        },
        None => EnvironmentValue { present: false, value: None },
    };
    ensure!(environment.value.as_ref().is_none_or(|value| value.len() <= 4096 && !value.contains('\0')),
        "invalid environment path");
    let home_path = dirs::home_dir().context("home unavailable")?.to_str().context("non UTF-8 home")?.to_owned();
    let builtin_path = crate::shared::handoff::builtin_captures_dir()
        .to_str().context("non UTF-8 built-in path")?.to_owned();
    ensure!(home_path.len() <= 4096 && builtin_path.len() <= 4096, "invalid native path fact");
    Ok(LocationFacts { saved, environment, home_path, builtin_path, revision: revision(&raw) })
}

/// Filesystem availability is an OS fact. Path selection and normalization stay
/// in the TypeScript Settings policy that calls this narrow probe.
pub fn probe(path: &Path) -> bool {
    std::fs::create_dir_all(path).is_ok()
        && std::fs::metadata(path).is_ok_and(|meta| meta.is_dir() && !meta.permissions().readonly())
}

pub(crate) fn experiment_in(path: &Path, name: &str) -> Result<bool> {
    // A failed read is not a successful read of a disabled flag.
    let config = config_from_value(read_raw(path)?);
    Ok(experiment_overridden(name) || experiment_enabled_in(&config, name))
}

fn snapshot(raw: &serde_json::Value, environment: Option<PathBuf>) -> Result<Snapshot> {
    let saved_path = stored(raw).and_then(serde_json::Value::as_str).filter(|s| configured_captures_dir(s).is_some())
        .map(|s| s.trim().to_owned());
    let (effective, source) = resolve_captures_dir(saved_path.as_deref(), environment);
    let effective_path = effective.to_str().context("non UTF-8 path")?.to_owned();
    ensure!(effective_path.len() <= 4096 && !effective_path.contains('\0'), "invalid effective path");
    ensure!(saved_path.as_ref().is_none_or(|s| s.len() <= 4096), "invalid saved path");
    Ok(Snapshot {
        custom: saved_path.is_some(), saved_path,
        display_path: crate::composition::command_line::tilde(&effective),
        effective_path, source, revision: revision(raw),
    })
}

/// `admit` runs after acquiring the existing config flock, against the fresh raw object.
/// Errors are fixed codes; callers must never forward config-store diagnostics to a renderer.
pub fn set_in(
    path: &Path, value: Option<&str>, expected: Option<&str>, admit: impl Fn() -> bool,
) -> std::result::Result<(), &'static str> {
    let value = value.map(str::trim).filter(|s| !s.is_empty());
    if value.is_some_and(|s| s.len() > 4096 || s.contains('\0') || configured_captures_dir(s).is_none()) {
        return Err("invalid_path");
    }
    let mut refusal = None;
    let result = update_config_allowed_in(path, &admit, |raw| {
        if !admit() { refusal = Some("admission_expired"); bail!("expired"); }
        if expected.is_some_and(|expected| revision(raw) != expected) {
            refusal = Some("conflict"); bail!("conflict");
        }
        edit_preference(raw, PREFERENCE, value.map(Into::into))
    });
    result.map_err(|error| {
        if error.is::<super::ConfigPublicationUncertain>() { return "outcome_unknown"; }
        refusal.unwrap_or_else(|| if !admit() { "admission_expired" } else { "config_write_failed" })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::{cell::Cell, rc::Rc};

    #[test]
    fn projected_path_reports_configured_or_overridden_without_creating_directories() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("missing");
        let config = serde_json::json!({"storage":{"capturesDir":directory}});
        assert_eq!(projected_path(&config, None), (directory.clone(), "configured"));
        assert!(!directory.exists());

        let override_path = root.path().join("override");
        assert_eq!(
            projected_path(&config, Some(override_path.clone())),
            (override_path.clone(), "environment")
        );
        assert!(!override_path.exists());
        fs::write(&directory, "synthetic file").unwrap();
        assert_eq!(projected_path(&config, None).1, "fallback");
    }

    #[test]
    fn capture_location_transaction_preserves_secrets_conflicts_expires_and_resets() {
        let dir = std::env::temp_dir().join(format!("cl-{}", crate::shared::ids::make_bundle_id()));
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, r#"{"secret":"keep","unknown":{"nested":true}}"#).unwrap();
        let first = read_in(&path).unwrap();
        // Preserve an unrelated edit made while a picker is open.
        set_config_value_in(&path, "otherSetting", "new".into()).unwrap();
        let mut current = read_raw(&path).unwrap();
        current["capturesDir"] = serde_json::Value::Null;
        fs::write(&path, serde_json::to_vec(&current).unwrap()).unwrap();
        let explicit_null = read_in(&path).unwrap();
        assert_ne!(first.revision, explicit_null.revision,
            "CAS fingerprints distinguish an absent preference from explicit JSON null");
        let chosen = dir.join("captures with é");
        assert_eq!(set_in(&path, chosen.to_str(), Some(&first.revision), || true), Err("conflict"));
        set_in(&path, chosen.to_str(), Some(&explicit_null.revision), || true).unwrap();
        let saved = read_in(&path).unwrap();
        assert_eq!(saved.saved_path.as_deref(), chosen.to_str());
        assert_eq!(saved.source, "configured");
        let mut raw = read_raw(&path).unwrap();
        assert_eq!(raw["storage"]["capturesDir"], chosen.to_str().unwrap());
        assert_eq!(raw["capturesDir"], chosen.to_str().unwrap());
        assert_eq!(raw["secret"], "keep");
        assert_eq!(raw["unknown"]["nested"], true);
        assert_eq!(raw["otherSetting"], "new");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(set_in(&path, None, Some(&first.revision), || true), Err("conflict"));
        assert_eq!(set_in(&path, None, Some(&saved.revision), || false), Err("admission_expired"));
        for invalid in ["relative", "~someone", "/bad\0path"] {
            assert_eq!(set_in(&path, Some(invalid), None, || true), Err("invalid_path"));
        }
        let next = dir.join("next captures");
        super::set_config_directory_sync_failure(true);
        assert_eq!(set_in(&path, Some(next.to_str().unwrap()), Some(&saved.revision), || true), Err("outcome_unknown"));
        let after_unknown = read_in(&path).unwrap();
        assert_eq!(after_unknown.saved_path.as_deref(), next.to_str());
        super::set_config_directory_sync_failure(true);
        assert_eq!(set_in(&path, next.to_str(), Some(&after_unknown.revision), || true), Err("outcome_unknown"), "publishing the same path still requires directory sync");
        let before_cancel = fs::read(&path).unwrap();
        let admitted = Rc::new(Cell::new(true));
        let hook_admitted = Rc::clone(&admitted);
        super::set_config_write_hook(Some(Box::new(move |point, _| {
            if point == "before_publish" {
                hook_admitted.set(false);
            }
        })));
        let third = dir.join("cancelled captures");
        let cancelled = set_in(&path, Some(third.to_str().unwrap()), Some(&after_unknown.revision), || admitted.get());
        super::set_config_write_hook(None);
        assert_eq!(cancelled, Err("admission_expired"));
        assert_eq!(fs::read(&path).unwrap(), before_cancel);
        let overridden = snapshot(&raw, Some(PathBuf::from("relative-env"))).unwrap();
        assert_eq!(overridden.source, "environment");
        assert_eq!(overridden.effective_path, "relative-env");
        assert_eq!(overridden.saved_path, saved.saved_path);
        let blocked = dir.join("file");
        fs::write(&blocked, "not a folder").unwrap();
        raw["storage"]["capturesDir"] = blocked.to_str().unwrap().into();
        assert_eq!(snapshot(&raw, None).unwrap().source, "fallback");
        set_in(&path, None, Some(&after_unknown.revision), || true).unwrap();
        assert!(stored(&read_raw(&path).unwrap()).is_none());
        assert_eq!(read_in(&path).unwrap().source, "builtin");
        fs::write(&path, "malformed").unwrap();
        assert_eq!(set_in(&path, None, None, || true), Err("config_write_failed"));
        assert!(read_in(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "malformed");
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(dir.join("target"), &path).unwrap();
        assert_eq!(set_in(&path, None, None, || true), Err("config_write_failed"));
        assert!(read_in(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}

#[derive(Debug)]
pub(crate) struct NoCaptures;

impl std::fmt::Display for NoCaptures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("No .apparent captures found")
    }
}

impl std::error::Error for NoCaptures {}

pub(super) fn newest_bundle(captures: &Path) -> Result<PathBuf> {
    let history = match capture_history(captures) {
        Err(error) if error.downcast_ref::<std::io::Error>()
            .is_some_and(|cause| cause.kind() == std::io::ErrorKind::NotFound) =>
        {
            return Err(NoCaptures.into());
        }
        result => result?,
    };
    history.into_iter().next().ok_or_else(|| NoCaptures.into())
}

#[test]
fn latest_reports_absent_capture_storage() {
    let folder = tempfile::tempdir().unwrap();
    assert!(newest_bundle(folder.path()).unwrap_err().is::<NoCaptures>());
    assert!(
        newest_bundle(&folder.path().join("missing"))
            .unwrap_err()
            .is::<NoCaptures>()
    );
}
