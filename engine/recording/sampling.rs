#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) enum Route {
    Screenshot,
    SystemPicker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) enum Rejection {
    PrivacyPrompt,
    FilterUnavailable,
    ScreenshotAcquisition,
    ScreenshotPixels,
    PickerStatusMissing,
    PickerFrameIncomplete,
    PickerPixels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum WorkerExit {
    Missing,
    Panicked,
    Returned,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub(crate) struct Sampling {
    pub route: Route,
    pub last_rejection: Option<Rejection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    worker_exit: Option<WorkerExit>,
}

impl Sampling {
    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn new(route: Route) -> Self {
        Self { route, last_rejection: None, worker_exit: None }
    }

    pub(crate) fn after_worker_exit<T>(mut self, result: &Option<std::thread::Result<T>>) -> Self {
        if self.last_rejection.is_none() {
            self.worker_exit = Some(match result {
                None => WorkerExit::Missing,
                Some(Err(_)) => WorkerExit::Panicked,
                Some(Ok(_)) => WorkerExit::Returned,
            });
        }
        self
    }
}
