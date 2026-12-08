fn start_desktop_permission_observation(
    screenshot: bool,
    telemetry: &SharedCaptureTelemetry,
) -> (bool, bool) {
    let initialized = screenshot || std::env::var_os("APPARENT_NO_ONBOARDING").is_some();
    let launch_without_grants = cfg!(target_os = "macos")
        && !initialized
        && !settings::onboarding::Progress::load().reopen_fix;
    if !screenshot {
        let sender = telemetry.ui_sender.clone();
        let mut launch = !initialized && !launch_without_grants;
        std::thread::spawn(move || {
            loop {
                let grants = crate::composition::observe_permissions();
                let launch = grants.is_some() && std::mem::take(&mut launch);
                if sender.send(LiveOverlayEvent::PermissionFacts(grants, launch)).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }
    (initialized || launch_without_grants, launch_without_grants)
}
