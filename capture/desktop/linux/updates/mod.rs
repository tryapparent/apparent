pub(crate) mod launch_handler;
pub(crate) mod microphone;
pub(crate) mod update;

use std::{fs, path::Path, process::Command, sync::mpsc, time::Duration};

use anyhow::{Context, Result};
use crate::capture::desktop::workflow::error_reporting::updates::{self, Stage};
use update::UpdateProgress;

include!("../../../../engine/native/desktop/updates/transfer.rs");

pub(super) fn get(url: &str, download: Option<(&Path, u64, &dyn Fn(UpdateProgress))>) -> Result<Vec<u8>> {
    if !url.starts_with("https://") {
        return Err(updates::failure(Stage::Validation, anyhow::anyhow!("update URL must use HTTPS")));
    }
    let mut cmd = Command::new("curl");
    cmd.args(["--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "10", "--user-agent", "Apparent", "--url", url]);
    cmd.args(["--write-out", CURL_HTTP_STATUS]);
    let output = if let Some((path, total_bytes, progress)) = download {
        cmd.args(["--fail", "--max-time", "1800", "--speed-limit", "1024", "--speed-time", "45", "--max-filesize", "1073741824"])
            .arg("--output").arg(path);
        receive_download(cmd, path, total_bytes, progress)?
    } else {
        cmd.args(["--fail-with-body", "--max-time", "15", "--max-filesize", "4194304"]);
        cmd.output().context("curl is required for updates")?
    };
    download_output(output)
}

fn receive_download(mut cmd: Command, path: &Path, total_bytes: u64, progress: &dyn Fn(UpdateProgress)) -> Result<std::process::Output> {
    let (done, finished) = mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        scope.spawn(move || { let _ = done.send(cmd.output()); });
        let mut last_bytes = 0;
        loop {
            match finished.recv_timeout(Duration::from_millis(250)) {
                Ok(output) => return output.context("curl is required for updates"),
                Err(mpsc::RecvTimeoutError::Disconnected) => anyhow::bail!("download worker stopped"),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let downloaded_bytes = fs::metadata(path).map_or(last_bytes, |meta| meta.len());
                    if downloaded_bytes != last_bytes {
                        last_bytes = downloaded_bytes;
                        progress(UpdateProgress::Downloading { downloaded_bytes, total_bytes });
                    }
                }
            }
        }
    })
}

#[cfg(test)]
#[path = "../../../../engine/native/desktop/updates/transfer_tests.rs"]
mod tests;
