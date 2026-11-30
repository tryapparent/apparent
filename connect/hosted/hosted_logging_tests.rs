//! Exercise the public upload command's output boundary in an isolated process.
use super::*;
use serde_json::json;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::PermissionsExt;

const CHILD: &str = "APPARENT_TEST_HOSTED_LOGGING";
const SENTINEL: &str = "SENSITIVE_HOSTED_LOGGING_SENTINEL";

#[test]
fn hosted_upload_logging_child() {
    let Some(bundle) = std::env::var_os(CHILD) else {
        return;
    };
    crate::shared::handoff::enable_experiment(HOSTED_SYNC);
    let bundle = PathBuf::from(bundle);
    // Establish fixture sensitivity at the unchanged, pre-redaction boundary.
    // A generic earlier trust failure must not make the output test pass.
    let raw = crate::shared::handoff::resolve_bundle_dir(&bundle)
        .and_then(|bundle| client().enqueue_explicit(&bundle));
    let error = match raw {
        Err(error) => error,
        Ok(_) => panic!("logging fixture unexpectedly admitted a capture"),
    };
    assert!(
        format!("{error:?}").contains(SENTINEL),
        "logging fixture did not reach a sensitive failure"
    );
    // Match main's anyhow error reporting, including the entire source chain.
    if let Err(error) = command(ConnectCommand::Upload { bundle }) {
        eprintln!("Error: {error:?}");
    }
}

#[test]
fn hosted_upload_logging_omits_sensitive_paths_and_error_contents() {
    // Like Fixture::new, normalize temporary aliases before private-state checks.
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "hosted-logging-{}",
        apparent_connect_client::test_support::fixture_id()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let config = root.join("config.json");
    fs::write(
        &config,
        serde_json::to_vec(&json!({
            "cloud": {"enabled": true, "uploadConsent": true,
                      "server": "https://example.invalid"}
        }))
        .unwrap(),
    )
    .unwrap();
    let bundle = root.join(format!("{SENTINEL}.apparent"));
    fs::DirBuilder::new().mode(0o700).create(&bundle).unwrap();
    fs::write(bundle.join("apparent.json"), b"{}").unwrap();
    let state = root.join("hosted");
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    let credential = state.join("upload.credential");
    // A syntactically valid JSON string yields a serde diagnostic containing
    // its contents when the production credential reader expects a struct.
    fs::write(&credential, serde_json::to_vec(SENTINEL).unwrap()).unwrap();
    fs::set_permissions(&credential, fs::Permissions::from_mode(0o600)).unwrap();

    for (input, classification) in [
        (bundle.clone(), "queue_unavailable"),
        (
            root.join(format!("missing-{SENTINEL}.apparent")),
            "invalid_bundle",
        ),
    ] {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "connect::hosted::hosted_logging_tests::hosted_upload_logging_child",
                "--nocapture",
            ])
            .env(CHILD, input)
            .env("APPARENT_CONFIG", &config)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "synthetic logging child ({classification}) failed: status={}\nstdout={}\nstderr={}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stdout.contains("1 passed"),
            "exact subprocess selected no test"
        );
        assert!(!stdout.contains(SENTINEL), "sensitive stdout");
        assert!(!stderr.contains(SENTINEL), "sensitive stderr");
        assert!(
            stderr.contains(classification),
            "missing diagnostic classification"
        );
        assert!(
            !stdout.contains("Queued hosted capture"),
            "false success acknowledgement"
        );
        assert!(
            !fs::read_dir(&state).unwrap().any(|entry| {
                entry
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "job")
            }),
            "failed admission published a job"
        );
    }
}

#[test]
fn hosted_inspect_and_zoom_shared_destinations_explain_private_retry() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let shared = root.join("shared");
    std::fs::create_dir(&shared).unwrap();
    std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(0o770)).unwrap();

    let id = "0123456789abcdef0123456789abcdef";
    for args in [&["inspect", id][..], &["zoom", id, "--at", "0:01"][..]] {
        let output = super::hosted_tests::inspect_subprocess(&root.join("config.json"), &shared, args);
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        let diagnostic = stderr.lines().next().unwrap_or_default();
        for expected in [
            "Connect download destination directory",
            "Unsafe shared or unowned directory tree",
            "group or other users have write permission",
            "Inspect defaults to the current working directory",
            "Retry from a private directory",
            "apparent inspect CAPTURE_ID --out /private/recording.apparent",
        ] {
            assert!(diagnostic.contains(expected), "{stderr}");
        }
        assert!(!stderr.contains(&*root.to_string_lossy()), "{stderr}");
    }
    assert!(std::fs::read_dir(&shared).unwrap().next().is_none());
}
