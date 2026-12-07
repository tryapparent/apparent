use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::sync::atomic::AtomicUsize;

static TERMINATED: AtomicBool = AtomicBool::new(false);

extern "C" fn terminate(_: libc::c_int) {
    TERMINATED.store(true, Ordering::Release);
}

#[test]
fn supervised_fixture_process() {
    let Some(path) = std::env::var_os("APPARENT_SUPERVISOR_TEST_DIR") else {
        return;
    };
    let mode = std::env::var("APPARENT_SUPERVISOR_TEST_MODE").unwrap();
    if is_child() {
        eprintln!("[123] Recording synthetic fixture");
        eprintln!("[124] emit_capture_shortcut");
        match mode.as_str() {
            "kill" => {
                eprintln!("[125] finish_recording invoked");
                FinishPhase::StoppingSource.emit();
                FinishPhase::PreparingBundle.emit();
                FinishPhase::BuildingBundle.emit();
                eprintln!("apparent-native-finish: publishing_bundle private transcript canary");
                unsafe {
                    libc::raise(libc::SIGKILL);
                }
            }
            "term" => loop {
                std::thread::sleep(Duration::from_millis(10));
            },
            "bus" => {
                eprintln!("[125] cancel_recording invoked");
                Cancellation::DiscardActiveRecording.emit();
                eprintln!("apparent-native-cancel: discard_returned private canary");
                unsafe {
                    assert_eq!(libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0), 0);
                    assert_ne!(libc::signal(libc::SIGBUS, libc::SIG_DFL), libc::SIG_ERR);
                    libc::raise(libc::SIGBUS);
                }
            }
            _ => {}
        }
        return;
    }
    unsafe {
        libc::signal(libc::SIGTERM, terminate as *const () as libc::sighandler_t);
    }
    run(Hooks {
        directory: path.into(),
        consent: || Some("initial".into()),
        deliver: |_, _, _, _| false,
        requested: || TERMINATED.load(Ordering::Acquire),
    })
    .unwrap();
}

#[test]
fn production_supervision_records_signal_and_removes_clean_exit_markers() {
    for mode in ["kill", "clean", "term", "bus"] {
        let directory = tempfile::tempdir().unwrap();
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "capture::desktop::workflow::error_reporting::native_supervisor::tests::supervised_fixture_process", "--nocapture"])
            .env("APPARENT_SUPERVISOR_TEST_DIR", directory.path())
            .env("APPARENT_SUPERVISOR_TEST_MODE", mode)
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut signalled = false;
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if mode == "term" && !signalled {
                let ready = fs::read_dir(directory.path())
                    .unwrap()
                    .flatten()
                    .any(|entry| {
                        read(&entry.path()).is_some_and(|record| record.stage == Stage::Shortcut)
                    });
                if ready {
                    unsafe {
                        libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
                    }
                    signalled = true;
                }
            }
            if Instant::now() >= deadline {
                for entry in fs::read_dir(directory.path()).unwrap().flatten() {
                    if let Some(record) = read(&entry.path()) {
                        if identity(record.child).as_deref() == Some(record.child_identity.as_str())
                        {
                            unsafe {
                                libc::kill(record.child as libc::pid_t, libc::SIGKILL);
                            }
                        }
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                panic!("supervision did not finish: {mode}");
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let records: Vec<_> = fs::read_dir(directory.path())
            .unwrap()
            .flatten()
            .filter_map(|entry| read(&entry.path()))
            .collect();
        if mode == "clean" {
            assert!(status.success());
            assert!(records.is_empty());
        } else {
            assert!(!status.success(), "fixture did not terminate for {mode}");
            assert_eq!(records.len(), 1);
            let expected_signal = match mode {
                "kill" => libc::SIGKILL,
                "bus" => libc::SIGBUS,
                _ => libc::SIGTERM,
            };
            assert_eq!(records[0].signal, Some(expected_signal));
            let diagnostics = records[0].diagnostics(None);
            if mode == "kill" {
                assert_eq!(diagnostics["last_stage"], "finishing");
                assert_eq!(diagnostics["last_finish_phase"], "building_bundle");
                let steps = diagnostics["recent_steps"].as_array().unwrap();
                assert_eq!(steps.last().unwrap()["checkpoint"]["finish_phase"], "building_bundle");
                assert!(steps.windows(2).all(|pair| pair[0]["elapsed_ms"].as_u64() <= pair[1]["elapsed_ms"].as_u64()));
                assert!(!diagnostics.to_string().contains("private transcript canary"));
            } else if mode == "bus" {
                assert_eq!(diagnostics["last_stage"], "cancelled");
                let steps = diagnostics["recent_steps"].as_array().unwrap();
                assert_eq!(steps.last().unwrap()["checkpoint"]["cancellation"], "discard_active_recording");
                assert!(!diagnostics.to_string().contains("private canary"));
            } else {
                assert_eq!(diagnostics["last_stage"], "shortcut");
                assert!(diagnostics["last_finish_phase"].is_null());
            }
            assert_eq!(records[0].supervisor, 0);
            assert!(records[0].exited_ms.is_some());
        }
    }
}

fn fixture() -> Record {
    Record {
        id: "cb02e8ec-35ed-4fb5-8afc-000000000001".into(),
        consent: Some("initial".into()),
        supervisor: 0,
        identity: String::new(),
        boot_marker: None,
        child: 0,
        child_identity: String::new(),
        created_ms: crate::shared::clock::now_epoch_ms(),
        exited_ms: Some(crate::shared::clock::now_epoch_ms()),
        build: "0.22.8 · 4373c3f".into(),
        revision: "4373c3f".into(),
        version: "0.22.8".into(),
        release: String::new(),
        release_id: String::new(),
        channel: "main".into(),
        environment: "production".into(),
        modified: false,
        stage: Stage::Shortcut,
        finish_phase: None,
        trace: Trace::default(),
        cgroup_oom_kill_increased: None,
        code: None,
        signal: Some(libc::SIGKILL),
        core_dumped: false,
        runtime_ms: 2000,
    }
}

#[test]
fn failed_delivery_survives_restart_with_same_event_identity() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    let record = fixture();
    save(&path, &record).unwrap();
    replay_with(directory.path(), || Some("initial".into()), |_| false);
    assert!(path.exists());
    let calls = AtomicUsize::new(0);
    replay_with(
        directory.path(),
        || Some("initial".into()),
        |pending| {
            assert_eq!(pending.id, record.id);
            assert_eq!(pending.signal, Some(libc::SIGKILL));
            assert_eq!(pending.build, "0.22.8 · 4373c3f");
            calls.fetch_add(1, Ordering::Relaxed);
            true
        },
    );
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(!path.exists());
}

#[test]
fn consent_generation_and_expiry_discard_without_delivery() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    for consent in [None, Some("different".into())] {
        save(&path, &fixture()).unwrap();
        replay_with(
            directory.path(),
            || consent.clone(),
            |_| panic!("expired consent sent"),
        );
        assert!(!path.exists());
    }
    let mut expired = fixture();
    expired.created_ms = 1;
    expired.exited_ms = Some(1);
    save(&path, &expired).unwrap();
    replay_with(
        directory.path(),
        || Some("initial".into()),
        |_| panic!("expired record sent"),
    );
    assert!(!path.exists());
}

#[test]
fn active_supervisor_is_not_a_crash_but_stale_identity_is() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    let mut record = fixture();
    record.supervisor = std::process::id();
    record.identity = identity(record.supervisor).unwrap();
    save(&path, &record).unwrap();
    replay_with(
        directory.path(),
        || Some("initial".into()),
        |_| panic!("live process reported"),
    );
    assert!(path.exists());
    record.identity = "stale".into();
    save(&path, &record).unwrap();
    replay_with(directory.path(), || Some("initial".into()), |_| true);
    assert!(!path.exists());
}

#[test]
fn interrupted_supervision_reports_boot_change_without_identifiers() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    let original_boot = "00000000-0000-4000-8000-000000000001";
    let other_boot = "00000000-0000-4000-8000-000000000002";
    for (started, current, expected) in [
        (None, Some(other_boot), serde_json::Value::Null),
        (Some(original_boot), None, serde_json::Value::Null),
        (Some(original_boot), Some(original_boot), false.into()),
        (Some(original_boot), Some(other_boot), true.into()),
    ] {
        let mut record = fixture();
        record.supervisor = std::process::id();
        record.identity = "stale".into();
        record.signal = None;
        record.exited_ms = None;
        record.boot_marker = started.map(|id| boot_marker(&record.id, id));
        save(&path, &record).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains(original_boot));
        replay_with(directory.path(), || Some("initial".into()), |record| {
            let diagnostics = record.diagnostics(current);
            assert_eq!(diagnostics["supervisor_lost"], true);
            assert_eq!(diagnostics["boot_changed"], expected);
            assert!(diagnostics["signal"].is_null());
            assert!(diagnostics["exit_code"].is_null());
            assert!(diagnostics["exited_at_ms"].is_null());
            assert!(!diagnostics.to_string().contains(original_boot));
            assert!(diagnostics.get("boot_marker").is_none());
            true
        });
        assert!(!path.exists());
    }
}

#[test]
fn private_records_reject_symlinks_modes_and_unknown_fields() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    save(&path, &fixture()).unwrap();
    let link = directory.path().join("link.json");
    symlink(&path, &link).unwrap();
    assert!(read(&link).is_none());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(read(&path).is_none());
    let mut value = serde_json::to_value(fixture()).unwrap();
    value["transcript"] = serde_json::json!("private content");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(read(&path).is_none());
}

#[test]
fn real_killed_process_leaves_only_allowlisted_stage() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    let record = Arc::new(Mutex::new(Some((path.clone(), fixture()))));
    let mut child = Command::new("/bin/sh").args(["-c", "printf '[123] Recording private window name\\n[124] emit_capture_shortcut\\nprivate transcript\\n' >&2; kill -KILL $$"])
            .stderr(Stdio::piped()).spawn().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let pipe = child.stderr.take().unwrap();
    let observed = record.clone();
    let reader_stop = stop.clone();
    let reader = std::thread::spawn(move || observe(pipe, reader_stop, observed));
    let status = child.wait().unwrap();
    stop.store(true, Ordering::Release);
    reader.join().unwrap();
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    assert_eq!(read(&path).unwrap().stage, Stage::Shortcut);
    let bytes = fs::read_to_string(path).unwrap();
    assert!(!bytes.contains("private window"));
    assert!(!bytes.contains("private transcript"));
}

#[test]
fn ordinary_stderr_cannot_create_a_stage() {
    assert_eq!(Observation::read(b"private text finish_recording invoked"), None);
    assert_eq!(Observation::read(b"[private] emit_capture_shortcut"), None);
    assert_eq!(Observation::read(b"[123] emit_capture_shortcut"), Some(Observation::Stage(Stage::Shortcut)));
    assert_eq!(Observation::read(b"apparent-native-cancel: discard_returned"), Some(Observation::Cancellation(Cancellation::DiscardReturned)));
}

#[test]
fn enabling_and_rotating_consent_discards_previous_context_without_restart() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    let mut record = fixture();
    refresh_consent(&path, &mut record, None);
    assert!(!path.exists());
    refresh_consent(&path, &mut record, Some("new".into()));
    assert_eq!(read(&path).unwrap().consent.as_deref(), Some("new"));
    assert_eq!(read(&path).unwrap().stage, Stage::Starting);
    record.stage = Stage::Finishing;
    record.finish_phase = Some(FinishPhase::StoppingSource);
    save(&path, &record).unwrap();
    refresh_consent(&path, &mut record, Some("another".into()));
    let current = read(&path).unwrap();
    assert_eq!(current.stage, Stage::Starting);
    assert_eq!(current.finish_phase, None);
    assert!(current.trace.is_empty());
}

#[test]
fn finish_phases_survive_inner_bundle_timing_and_reset_for_a_new_recording() {
    let mut record = fixture();
    Observation::read(b"[123] finish_recording invoked").unwrap().apply(&mut record, 1);
    Observation::read(FinishPhase::BuildingBundle.marker().as_bytes()).unwrap().apply(&mut record, 1);
    Observation::read(b"[124] finish timings: synthetic").unwrap().apply(&mut record, 1);
    assert_eq!(record.finish_phase, Some(FinishPhase::BuildingBundle));
    Observation::read(FinishPhase::PublishingBundle.marker().as_bytes()).unwrap().apply(&mut record, 1);
    assert_eq!(record.finish_phase, Some(FinishPhase::PublishingBundle));
    Observation::read(b"[125] Recording synthetic").unwrap().apply(&mut record, 1);
    assert_eq!(record.finish_phase, None);
    record.consent = None;
    assert!(!Observation::read(FinishPhase::StoppingSource.marker().as_bytes()).unwrap().apply(&mut record, 1));
    assert_eq!(record.finish_phase, None);
}

#[test]
fn orphaned_live_recorder_is_not_reported() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pending.json");
    let mut record = fixture();
    record.child = std::process::id();
    record.child_identity = identity(record.child).unwrap();
    save(&path, &record).unwrap();
    replay_with(
        directory.path(),
        || Some("initial".into()),
        |_| panic!("live recorder reported"),
    );
    assert!(path.exists());
    record.child_identity = "old process".into();
    save(&path, &record).unwrap();
    replay_with(directory.path(), || Some("initial".into()), |_| true);
    assert!(!path.exists());
}

#[test]
fn retries_and_retention_are_bounded() {
    let directory = tempfile::tempdir().unwrap();
    for index in 0..20 {
        save(&directory.path().join(format!("{index}.json")), &fixture()).unwrap();
    }
    let attempts = AtomicUsize::new(0);
    replay_with(
        directory.path(),
        || Some("initial".into()),
        |_| {
            attempts.fetch_add(1, Ordering::Relaxed);
            false
        },
    );
    assert_eq!(attempts.load(Ordering::Relaxed), 4);
    assert_eq!(
        fs::read_dir(directory.path())
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .count(),
        16
    );
}
