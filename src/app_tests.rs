//! Tests that drive the window logic.

use crate::*;

#[cfg(test)]
mod progress_ui_tests {
    use super::*;

    fn draw(
        ctx: &egui::Context,
        job: &mut Option<Job>,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1260.0, 780.0))),
                events,
                ..Default::default()
            },
            |ui| App::progress_window(job, ui.ctx()),
        );
        output.textures_delta.clear();
        output
    }

    fn click(ctx: &egui::Context, job: &mut Option<Job>, label: &str) {
        draw(ctx, job, vec![]);
        let output = draw(ctx, job, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("button not rendered: {label}"));
        draw(
            ctx,
            job,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        draw(
            ctx,
            job,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }

    #[test]
    fn background_keeps_work_running_and_cancel_signals_the_worker() {
        let ctx = egui::Context::default();
        let control = progress::Control::new("Extracting files", 6, 1);
        let (tx, rx) = mpsc::channel();
        let (go, wait) = mpsc::channel();
        let worker_control = control.clone();
        let worker = std::thread::spawn(move || {
            wait.recv().unwrap();
            tx.send(progress::run(worker_control, || {
                JobOut::Msg(
                    progress::copy("readme.txt", 6, &mut &b"readme"[..], std::io::sink())
                        .map(|_| "Done".into())
                        .map_err(|e| e.to_string()),
                )
            }))
            .unwrap();
        });
        let mut job = Some(Job {
            title: "Extracting".into(),
            progress: control.clone(),
            background: false,
            rx,
            start: Instant::now(),
        });
        click(&ctx, &mut job, "Run in background");
        assert!(job.as_ref().unwrap().background);
        assert!(!control.cancel.is_cancelled());
        go.send(()).unwrap();
        let result = job
            .as_ref()
            .unwrap()
            .rx
            .recv_timeout(Duration::from_secs(5))
            .unwrap();
        assert!(!result.failed());
        assert_eq!(control.snapshot().done, 6);
        worker.join().unwrap();
        job.as_mut().unwrap().background = false;
        click(&ctx, &mut job, "Cancel");
        assert!(control.cancel.is_cancelled());
        assert!(progress::run(control, progress::check).is_err());
    }
}

#[cfg(test)]
mod extraction_ui_tests {
    use super::*;

    #[test]
    fn extraction_opens_options_with_safe_defaults_without_starting_work() {
        let mut app = App::new(None, vec![]);
        app.path = Some(PathBuf::from("sample.zip"));
        app.entries.push(Entry {
            path: "readme.txt".into(),
            size: 8,
            ..Default::default()
        });
        app.selected.insert("readme.txt".into());
        app.destinations.push(PathBuf::from("target"));
        app.extract(true);
        assert!(app.dialog == Dialog::Extract(true));
        assert!(app.extract_policy == extraction::Conflict::Skip);
        assert!(!app.extract_open);
        assert!(app.job.is_none());
        assert_eq!(app.extract_destination, "target");
        assert!(app.selected.contains("readme.txt"));
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1260.0, 780.0))),
            ..Default::default()
        };
        let mut first = ctx.run_ui(input(), |ui| app.dialogs(ui.ctx()));
        first.textures_delta.clear();
        let mut output = ctx.run_ui(input(), |ui| app.dialogs(ui.ctx()));
        output.textures_delta.clear();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        assert!(
            labels
                .iter()
                .any(|text| text.contains("Skip existing files"))
        );
        assert!(
            labels
                .iter()
                .any(|text| text.contains("Replace existing files"))
        );
        assert!(
            labels
                .iter()
                .any(|text| text.contains("Rename extracted files"))
        );
        assert!(app.job.is_none());
    }
}

#[cfg(test)]
mod password_tests {
    use super::*;

    fn encrypted_app() -> App {
        let mut app = App::new(None, vec![]);
        app.path = Some(PathBuf::from("encrypted.rar"));
        app.entries.push(Entry {
            path: "readme.txt".into(),
            encrypted: true,
            ..Default::default()
        });
        app.selected.insert("readme.txt".into());
        app
    }

    #[test]
    fn entering_password_readies_archive_without_testing_or_changing_selection() {
        let mut app = encrypted_app();
        app.test_blocked = true;
        app.in1 = "secret".into();
        app.submit_password(Act::Unlock, &egui::Context::default());
        assert_eq!(app.password, "secret");
        assert!(app.in1.is_empty());
        assert!(app.job.is_none());
        assert!(app.dialog == Dialog::None);
        assert!(app.selected.contains("readme.txt"));
        assert!(!app.needs_password());
        assert!(!app.test_blocked);
    }

    #[test]
    fn operations_prompt_only_when_requested_and_empty_password_does_not_start_work() {
        let mut app = encrypted_app();
        let ctx = egui::Context::default();
        assert!(app.dialog == Dialog::None);
        app.extract(false);
        assert!(app.dialog == Dialog::Password(Act::Extract(false)));
        assert!(app.job.is_none());
        app.dialog = Dialog::None;
        app.view(&ctx);
        assert!(app.dialog == Dialog::Password(Act::View));
        app.submit_password(Act::View, &ctx);
        assert!(app.dialog == Dialog::Password(Act::View));
        assert!(app.job.is_none());
        assert!(app.error);
        app.in1 = "secret".into();
        app.submit_password(Act::View, &ctx);
        let preview = app
            .job
            .take()
            .expect("password should resume only the requested preview");
        assert_eq!(preview.title, "Preparing preview");
        preview.rx.recv_timeout(Duration::from_secs(5)).unwrap();
        app.password.clear();
        app.dialog = Dialog::None;
        app.test();
        assert!(app.dialog == Dialog::Password(Act::Test));
        app.in1 = "secret".into();
        app.submit_password(Act::Test, &ctx);
        let job = app.job.take().expect("explicit Test should start a test");
        assert_eq!(job.title, "Testing archive");
        job.rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }
}
