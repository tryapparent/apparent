mod note_tip {
    use std::path::Path;

    include!(concat!(env!("OUT_DIR"), "/note-tip.rs"));

    pub(super) const MESSAGE: &str = "Double-tap Shift to add a note";

    pub(super) fn record_start(path: &Path) -> bool {
        let mut due = false;
        let result = crate::shared::handoff::update_onboarding_progress_in(
            path, "doubleShiftNoteStarts", |_| true, |entry| {
                let previous = entry.as_u64().unwrap_or_default();
                let (next, show_tip) = STARTS[previous.min((STARTS.len() - 1) as u64) as usize];
                anyhow::ensure!(next > previous, "Note lesson is complete");
                *entry = next.into();
                due = show_tip;
                Ok(())
            },
        );
        result.is_ok() && due
    }

    pub(super) fn claim_draw_tip(path: &Path) -> Option<u32> {
        crate::shared::handoff::update_onboarding_progress_in(path, "drawTipShown", |config| {
            let Some(onboarding) = config.get("onboarding").and_then(serde_json::Value::as_object) else {
                return false;
            };
            let flag = |key| onboarding.get(key).and_then(serde_json::Value::as_bool) == Some(true);
            let complete = flag("firstCaptureCompleted")
                || (flag("shortcutChosen") && onboarding.get("shortcutTestedFor")
                    .and_then(serde_json::Value::as_str).is_some_and(|shortcut| !shortcut.is_empty()));
            let index = usize::from(flag("seen")) | (usize::from(complete) << 1)
                | (usize::from(onboarding.contains_key("drawTipShown")) << 2);
            DRAW_DUE[index]
        }, |entry| {
            *entry = true.into();
            Ok(())
        }).ok().map(|()| DRAW_DURATION_MS)
    }

    pub(super) fn active(elapsed_ms: u64) -> bool {
        elapsed_ms < DURATION_MS
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn drawing_reminder_requires_finished_setup_and_is_claimed_once() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("config.json");
            std::fs::write(&path, r#"{"onboarding":{"seen":true}}"#).unwrap();
            assert_eq!(claim_draw_tip(&path), None);
            std::fs::write(&path, r#"{"onboarding":{"seen":false,"shortcutChosen":true,"shortcutTestedFor":"Shift+R"}}"#).unwrap();
            assert_eq!(claim_draw_tip(&path), None);

            for progress in [
                r#"{"seen":true,"shortcutChosen":true,"shortcutTestedFor":"Shift+R","doubleShiftNoteStarts":2}"#,
                r#"{"seen":true,"firstCaptureCompleted":true,"doubleShiftNoteStarts":2}"#,
            ] {
                std::fs::write(&path, format!(r#"{{"onboarding":{progress},"microphoneEnabled":false}}"#)).unwrap();
                assert_eq!(claim_draw_tip(&path), Some(12000));
                assert_eq!(claim_draw_tip(&path), None);
                let config: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                assert_eq!(config["onboarding"]["drawTipShown"], true);
                assert_eq!(config["onboarding"]["doubleShiftNoteStarts"], 2);
                assert_eq!(config["microphoneEnabled"], false);
            }
        }

        #[test]
        fn the_third_start_claims_the_tip_once_and_preserves_other_config() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("config.json");
            std::fs::write(&path, r#"{"onboarding":{"seen":true},"experiments":{"doubleShiftNotes":false}}"#).unwrap();
            assert_eq!((0..5).map(|_| record_start(&path)).collect::<Vec<_>>(), [false, false, true, false, false]);
            let config: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(config["onboarding"]["doubleShiftNoteStarts"], 3);
            assert_eq!(config["onboarding"]["seen"], true);
            assert_eq!(config["experiments"]["doubleShiftNotes"], false);
            assert!(active(7999));
            assert!(!active(8000));
        }
    }
}

impl crate::capture::desktop::ApparentCoordinator {
    fn observe_recording_tips(&mut self) {
        self.observe_note_tip();
        self.observe_draw_tip();
    }

    fn recording_draw_tip(&self) -> Option<u32> {
        self.electron_pill.as_ref().and_then(|session| session.draw_tip(self.capture_generation))
    }

    fn observe_draw_tip(&mut self) {
        use crate::capture::desktop::CaptureSource;
        if self.capture_local_practice
            || self.current_capture_is_report()
            || !self.electron_pill_routed
            || self.electron_pill.as_ref().is_none_or(|session| session.draw_tip_checked(self.capture_generation))
            || !self.reveal.presentation.actions.iter().any(|action| action.id == "finish" && action.enabled)
            || !self.active_recording.as_ref().is_some_and(|recording| recording.user_started
                && matches!(&recording.source, CaptureSource::Screen { session, .. } if session.has_frames()))
        {
            return;
        }
        let duration = note_tip::claim_draw_tip(&crate::shared::handoff::default_config_path());
        self.electron_pill.as_mut().unwrap().check_draw_tip(self.capture_generation, duration);
    }

    fn observe_note_tip(&mut self) {
        use crate::capture::desktop::CaptureSource;
        if self.capture_local_practice
            || !self.telemetry.has_note_editor()
            || !self.electron_pill_routed
            || !self.active_recording.as_ref().is_some_and(|recording|
                matches!(&recording.source, CaptureSource::Screen { session, .. } if session.has_frames()))
        {
            return;
        }
        if let Some(notes) = self.note_ui.as_mut()
            && !notes.tip_checked
        {
            notes.tip_checked = true;
            if note_tip::record_start(&crate::shared::handoff::default_config_path()) {
                notes.tip_since = Some(std::time::Instant::now());
            }
        }
    }

    fn recording_note_tip(&self) -> Option<&'static str> {
        let since = self.note_ui.as_ref()?.tip_since?;
        note_tip::active(since.elapsed().as_millis() as u64).then_some(note_tip::MESSAGE)
    }
}
