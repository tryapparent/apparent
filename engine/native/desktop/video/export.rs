fn export_latest_video(
    done: impl FnOnce(&'static str) + Send + 'static,
) -> Result<(), &'static str> {
    use std::sync::atomic::Ordering;
    if EXPORTING.swap(true, Ordering::SeqCst) {
        return Err("busy");
    }
    let say = |text: Option<String>| {
        if let Ok(mut status) = EXPORT_STATUS.lock() {
            *status = text;
        }
    };
    #[cfg(target_os = "linux")]
    say(Some("Choosing export destination…".into()));
    #[cfg(not(target_os = "linux"))]
    say(Some("Exporting…".into()));
    let spawned = std::thread::Builder::new()
        .name("apparent-export".into())
        .spawn(move || {
            let result = crate::shared::handoff::load_bundle(std::path::Path::new("latest")).and_then(
                |(dir, bundle)| {
                    #[cfg(target_os = "linux")]
                    let out = match platform::choose_export_destination(
                        &crate::capture::engine::export::default_output(&dir),
                    )? {
                        Some(path) => Some(path),
                        None => return Ok(None),
                    };
                    #[cfg(not(target_os = "linux"))]
                    let out = None;
                    let options = crate::capture::engine::export::Options {
                        out,
                        background: true,
                        audio: crate::capture::engine::export::AudioPolicy::RecordedIfAvailable,
                        ..Default::default()
                    };
                    crate::capture::engine::export::export(&dir, &bundle, &options, &mut |fraction| {
                        say(Some(format!("Exporting {}%", (fraction * 100.0) as u32)));
                    })
                    .map(Some)
                },
            );
            let outcome = match result {
                Ok(Some(exported)) => {
                    apparent_log(format!("Exported {}", crate::capture::engine::export::describe(&exported)));
                    say(Some("Exported".into()));
                    #[cfg(target_os = "linux")]
                    crate::capture::desktop::linux::shell::notify(
                        "Video exported",
                        &format!("Saved {}", exported.path.display()),
                    );
                    let _ = crate::shared::handoff::reveal_path(&exported.path);
                    "saved"
                }
                Ok(None) => {
                    say(Some("Export cancelled".into()));
                    "cancelled"
                }
                Err(error) if error.is::<crate::shared::handoff::NoCaptures>() => {
                    say(Some("No captures to export".into()));
                    "no-capture"
                }
                Err(error) => {
                    apparent_log(format!("Video export failed: {error:#}"));
                    workflow::error_reporting::report(workflow::error_reporting::Failure::VideoExport);
                    #[cfg(target_os = "linux")]
                    {
                        let detail = format!("{error:#}");
                        say(Some(format!(
                            "Export failed: {}",
                            detail.chars().take(120).collect::<String>()
                        )));
                        crate::capture::desktop::linux::shell::notify("Video export failed", &detail);
                    }
                    #[cfg(not(target_os = "linux"))]
                    say(Some("Export failed".into()));
                    "failed"
                }
            };
            #[cfg(not(target_os = "linux"))]
            {
                std::thread::sleep(Duration::from_secs(4));
                say(None);
            }
            EXPORTING.store(false, Ordering::SeqCst);
            done(outcome);
        });
    if let Err(error) = spawned {
        #[cfg(target_os = "linux")]
        {
            say(Some("Export failed: could not start worker; retry".into()));
            crate::capture::desktop::linux::shell::notify(
                "Video export failed",
                &format!("Could not start export worker: {error}"),
            );
        }
        #[cfg(not(target_os = "linux"))]
        {
            apparent_log(format!("Could not start export worker: {error}"));
            say(None);
        }
        EXPORTING.store(false, Ordering::SeqCst);
        return Err("failed");
    }
    Ok(())
}

fn start_video_export() {
    let _ = export_latest_video(|_| {});
}
