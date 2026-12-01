#[derive(Clone, Debug)]
pub enum Event {
    Presentation { generation: u64, event: Box<Event> },
    Action(Action),
    Grants(Grants),
    Microphones(crate::capture::engine::runtime::audio::mic::Inputs),
    #[cfg(target_os = "linux")]
    UpdateProgress(crate::capture::desktop::linux::update::UpdateProgress),
    #[cfg(target_os = "linux")]
    UpdateChecked(Result<&'static str, (String, Option<UpdateFailure>)>),
    Tick,
    RecordingLevel { meter: u64, level: f32 },
    RecordingExportResult { request: u32, outcome: &'static str },
    Exited,
}

impl Event {
    pub(super) fn for_presentation(self, current: u64) -> Option<Self> {
        match self {
            Self::Presentation { generation, event } if generation == current => Some(*event),
            Self::Presentation { .. } => None,
            event => Some(event),
        }
    }
}

impl Session {
    fn export_video(&mut self, request: u32) -> Effect {
        if self.pane == Some(Pane::Recording) {
            let events = self.events.clone();
            let generation = self.generation;
            let result = super::super::export_latest_video(move |outcome| {
                events(Event::Presentation {
                    generation,
                    event: Box::new(Event::RecordingExportResult { request, outcome }),
                });
            });
            if let Err(outcome) = result {
                self.recording_export_result(request, outcome);
            }
        }
        Effect::None
    }

    fn recording_export_result(&mut self, request: u32, outcome: &'static str) -> Effect {
        if self.pane == Some(Pane::Recording) {
            self.send(&serde_json::json!({
                "type": "recording-export-result",
                "request": request,
                "outcome": outcome
            }));
        }
        Effect::None
    }
}
