use super::*;
use std::io::{Read, Write};

#[test]
fn release_request_timeout_before_http_preserves_only_completed_connection_timings() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        listener.set_nonblocking(true).unwrap();
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(std::time::Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("fixture accept failed: {error}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        assert!(std::io::copy(&mut stream, &mut std::io::sink()).unwrap() > 0);
    });
    let output = Command::new("curl").args([
        "--disable", "--silent", "--show-error", "--noproxy", "*",
        "--connect-timeout", "1", "--max-time", "2",
        "--write-out", CURL_HTTP_STATUS, "--url", &url,
    ]).output().unwrap();
    server.join().unwrap();
    let error = updates::failure(Stage::ReleaseListFetch, download_output(output).unwrap_err());
    let payload = crate::capture::desktop::workflow::error_reporting::update_payload_for_test(
        &error, updates::Trigger::User,
    );
    let data = &payload["properties"]["updater"];
    assert_eq!(data["exit_code"], 28);
    assert!(data["http_status"].is_null());
    assert_eq!(data["downloaded_bytes"], 0);
    assert!(data["tcp_ms"].as_u64().unwrap() < data["transfer_ms"].as_u64().unwrap());
    assert!(data.get("tls_ms").is_none());
    assert!(!payload.to_string().contains(&url));
    assert!(!payload.to_string().contains("127.0.0.1"));
}

#[test]
fn partial_release_response_reports_timing_and_expected_bytes() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        stream.read(&mut [0; 4096]).unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 8192\r\n\r\nprivate-body").unwrap();
        assert_eq!(stream.read(&mut [0; 1]).unwrap(), 0);
    });
    let output = Command::new("curl").args([
        "--silent", "--show-error", "--fail-with-body", "--noproxy", "*",
        "--max-time", "2", "--write-out", CURL_HTTP_STATUS, "--url", &url,
    ]).output().unwrap();
    server.join().unwrap();
    let error = updates::failure(Stage::ReleaseListFetch, download_output(output).unwrap_err());
    let payload = crate::capture::desktop::workflow::error_reporting::update_payload_for_test(
        &error, updates::Trigger::Automatic,
    );
    assert_eq!(payload["properties"]["diagnostics_schema_version"], 7);
    let data = &payload["properties"]["updater"];
    assert_eq!(data["exit_code"], 28);
    assert_eq!(data["http_status"], 200);
    assert_eq!(data["expected_bytes"], 8192);
    assert_eq!(data["downloaded_bytes"], 12);
    assert!(data["first_byte_ms"].as_u64().unwrap() < data["transfer_ms"].as_u64().unwrap());
    assert!(data.get("tcp_ms").is_none());
    assert!(!payload.to_string().contains("private-body"));
}

#[test]
fn only_the_documented_public_history_cap_is_classified() {
    use std::os::unix::process::ExitStatusExt;
    for (code, body, expected) in [
        (422, r#"{"message":"Only the first 1000 results are available."}"#, true),
        (422, r#"{"message":"Validation Failed"}"#, false),
        (503, r#"{"message":"Only the first 1000 results are available."}"#, false),
    ] {
        let error = download_output(std::process::Output {
            status: std::process::ExitStatus::from_raw(22 << 8),
            stdout: body.as_bytes().to_vec(),
            stderr: format!("APPARENT_HTTP_STATUS:{code}\n").into_bytes(),
        }).unwrap_err();
        assert_eq!(error.chain().any(|cause| cause.is::<PublicReleaseLimit>()), expected);
    }
}

#[test]
fn asset_download_reports_partial_bytes_before_real_curl_exits() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("image.download");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (observed, finish) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        stream.read(&mut [0; 4096]).unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 16384\r\nConnection: close\r\n\r\n").unwrap();
        stream.write_all(&[1; 8192]).unwrap();
        assert_eq!(finish.recv_timeout(Duration::from_secs(4)).unwrap(),
            UpdateProgress::Downloading { downloaded_bytes: 8192, total_bytes: 16384 });
        stream.write_all(&[2; 8192]).unwrap();
    });
    let mut cmd = Command::new("curl");
    cmd.args(["--silent", "--show-error", "--fail", "--noproxy", "*", "--max-time", "5", "--url", &url, "--output"]).arg(&path);
    let result = receive_download(cmd, &path, 16384, &|event| { let _ = observed.send(event); }).unwrap();
    assert!(result.status.success());
    server.join().unwrap();
    let bytes = fs::read(path).unwrap();
    assert_eq!(bytes.len(), 16384);
    assert!(bytes[..8192].iter().all(|&byte| byte == 1));
    assert!(bytes[8192..].iter().all(|&byte| byte == 2));
}
