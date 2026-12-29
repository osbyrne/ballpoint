use app_updater::{Action, Outcome};
use std::thread::{self, JoinHandle};

#[derive(Default)]
pub struct Updates {
    task: Option<JoinHandle<std::io::Result<Outcome>>>,
    outcome: Option<Outcome>,
    installing: bool,
}

impl Updates {
    pub fn label(&self) -> String {
        if self.task.is_some() {
            return if self.installing {
                "Installing…"
            } else {
                "Checking…"
            }
            .into();
        }
        match &self.outcome {
            Some(Outcome::Available(version)) => format!("Install {version} and restart"),
            Some(Outcome::Store | Outcome::Delegated) => "Open Nix App Store".into(),
            _ => "Check for updates".into(),
        }
    }

    pub fn start(&mut self) {
        if self.task.is_some() {
            return;
        }
        let action = match self.outcome.take() {
            Some(Outcome::Available(version)) => Action::Install(version),
            Some(Outcome::Store | Outcome::Delegated) => Action::OpenStore,
            _ => Action::Check,
        };
        self.installing = matches!(action, Action::Install(_));
        self.task = Some(thread::spawn(move || {
            app_updater::update(
                "osbyrne/ballpoint",
                "Ballpoint-{version}-macos-arm64.dmg",
                action,
            )
        }));
    }

    pub fn poll(&mut self, notice: &mut Option<String>, tx: &mut rune::Tx) -> bool {
        if !self.task.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        let result = self
            .task
            .take()
            .unwrap()
            .join()
            .unwrap_or_else(|_| Err(std::io::Error::other("Updater stopped")));
        match result {
            Err(error) => *notice = Some(error.to_string()),
            Ok(outcome) => {
                *notice = match outcome {
                    Outcome::Current => Some("Ballpoint is up to date.".into()),
                    Outcome::External => Some("Update through your Nix profile or flake.".into()),
                    Outcome::Available(_) => {
                        Some("Restarting will close all tabs. Save your work first.".into())
                    }
                    Outcome::Restarting => {
                        tx.quit();
                        None
                    }
                    _ => None,
                };
                self.outcome = Some(outcome);
            }
        }
        true
    }
}
