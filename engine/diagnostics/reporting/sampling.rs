use super::*;
use crate::capture::engine::runtime::recording::diagnostics::{
    Stage, sampling::{Rejection, Route, Sampling}, with_sampling,
};

#[test]
fn finalization_report_identifies_real_empty_frame_failure_without_private_content() {
    let mut rejected = Sampling::new(Route::Screenshot);
    rejected.last_rejection = Some(Rejection::PrivacyPrompt);
    check_empty_frame_report(rejected.after_worker_exit(&Some(Ok(()))), json!({
        "route": "screenshot", "last_rejection": "privacy_prompt",
    }));
    check_empty_frame_report(Sampling::new(Route::Screenshot).after_worker_exit(&Some(Ok(()))), json!({
        "route": "screenshot", "last_rejection": null, "worker_exit": "returned",
    }));
}

fn check_empty_frame_report(sampling: Sampling, expected: Value) {
    let scratch = Scratch::new();
    let movie = scratch.0.join("private-recording-canary.mp4");
    std::fs::write(&movie, b"synthetic movie").unwrap();
    let target = serde_json::from_value(json!({"mode":"display","displayId":0,"frame":{"x":0,"y":0,"width":32,"height":32,"scale":1}})).unwrap();
    let finalized = crate::capture::engine::bundle::bundle_processing::finalize_capture_bundle(
        &scratch.0, target,
        crate::capture::engine::runtime::ScreenRecording {
            frames: vec![], video: Some(movie),
            duration_ms: 100, video_offset_ms: 0, video_ink: None,
        }, vec![], vec![], None, None, Default::default(), None,
    );
    let error = with_sampling(finalized, Stage::Publication, Some(sampling)).unwrap_err();
    assert!(error.to_string().contains("private-recording-canary.mp4"));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}/i/v0/e/", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut stream = accept(&listener);
        let payload = request(&mut stream);
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        payload
    });
    let reporter = Reporter::start(scratch.config(), "phc_synthetic".into(), endpoint).unwrap();
    reporter.enqueue(|consent| Report::finalization(&error, std::panic::Location::caller(), consent));
    let payload = server.join().unwrap();
    assert_eq!(payload["properties"]["finalization"]["screen_sampling"], expected);
    let stages = payload["properties"]["finalization"]["stages"].as_array().expect("structured finalization stages");
    assert!(stages.iter().any(|frame| frame["stage"] == "no_safe_frames"));
    assert!(stages.iter().any(|frame| frame["file"] == "capture/engine/bundle/bundle_processing.rs" && frame["line"].as_u64().unwrap() > 0));
    let serialized = payload.to_string();
    for private in ["private-recording-canary", "synthetic movie", scratch.0.to_str().unwrap(), "No screen frames were captured"] {
        assert!(!serialized.contains(private), "leaked {private}");
    }
}
