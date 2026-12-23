use crate::{APP_PAUSE_MINUTES, Access, AppCatalog, Pause, PauseSpan, Setting, Why};

const MENU_TEXT_CHARS: usize = 100;

pub const RESUME_LABEL: &str = "Resume";
pub const QUIT_LABEL: &str = "Quit";
pub const RETRY_LABEL: &str = "Retry";
pub const PAUSE_MEMORY_LABEL: &str = "Pause memory";
pub const RESUME_MEMORY_LABEL: &str = "Resume memory";
pub const FORGET_MENU_LABEL: &str = "Forget where the last suggestion came from";
pub const FORGET_ITEM_LABEL: &str = "Forget this item";
pub const KEEP_NOTHING_LABEL: &str = "Keep nothing from this window";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    Pause(PauseSpan),
    Resume,
    ChangeApp,
    PauseApp,
    PauseMemory(PauseSpan),
    ResumeMemory,
    ForgetItem,
    ForgetApp,
    KeepNothing,
    Open,
    Retry,
    Quit,
    ResumeApp(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForegroundApp {
    pub name: String,
    pub access: Access,
    pub switch: Option<Setting>,
    pub paused_until: Option<String>,
}

impl ForegroundApp {
    pub fn can_pause(&self) -> bool {
        self.paused_until.is_some() || matches!(self.access, Access::On | Access::OptedIn)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgetChoice {
    pub label: String,
    pub app: String,
}

impl ForgetChoice {
    pub fn app_label(&self) -> String {
        format!(
            "Forget everything from {} and stop remembering it",
            menu_line(&self.app)
        )
    }

    pub fn source_label(&self, hide_detail: bool) -> String {
        if hide_detail {
            format!("from {}", menu_line(&self.app))
        } else {
            self.label.clone()
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct TrayView {
    pub status: String,
    pub tooltip: Option<String>,
    pub can_retry: bool,
    pub active: bool,
    pub pause: Option<Pause>,
    pub foreground: Option<ForegroundApp>,
    pub memory: bool,
    pub memory_pause: Option<Pause>,
    pub forget: Option<ForgetChoice>,
    pub window: bool,
    pub why: Option<Why>,
    pub waiting: usize,
}

impl TrayView {
    pub fn can_forget(&self) -> bool {
        self.forget.is_some()
    }

    pub fn memory_resume_label(&self) -> String {
        match &self.memory_pause {
            Some(Pause::Until(until)) => format!("Memory paused until {until} \u{2014} Resume"),
            Some(Pause::UntilResumed) => "Memory paused \u{2014} Resume".to_string(),
            _ => RESUME_MEMORY_LABEL.to_string(),
        }
    }

    pub fn waiting_label(&self) -> Option<String> {
        match self.waiting {
            0 => None,
            1 => Some("1 thing waiting for you".to_string()),
            count => Some(format!("{count} things waiting for you")),
        }
    }

    pub fn memory_resumable(&self) -> bool {
        self.memory && self.memory_pause.is_some()
    }

    pub fn app_label(&self) -> String {
        match &self.foreground {
            Some(ForegroundApp {
                name,
                access: Access::Off,
                switch: Some(_),
                ..
            }) => format!("Turn on in {name}"),
            Some(ForegroundApp {
                name,
                access: Access::Off,
                ..
            }) => format!("Turned off in {name}"),
            Some(ForegroundApp {
                name,
                access: Access::OffByDefault,
                ..
            }) => format!("Allow Pith in {name}"),
            Some(ForegroundApp { name, .. }) => format!("Turn off in {name}"),
            None => "Turn off in this app".to_string(),
        }
    }

    pub fn timed_label(&self) -> String {
        match &self.foreground {
            Some(ForegroundApp {
                name,
                paused_until: Some(until),
                ..
            }) => format!("Off in {name} until {until} \u{2014} resume"),
            Some(ForegroundApp { name, .. }) => {
                format!("Turn off in {name} for {APP_PAUSE_MINUTES} min")
            }
            None => format!("Turn off in this app for {APP_PAUSE_MINUTES} min"),
        }
    }

    pub fn can_pause_app(&self) -> bool {
        self.foreground
            .as_ref()
            .is_some_and(ForegroundApp::can_pause)
    }

    pub fn can_change_app(&self) -> bool {
        matches!(&self.foreground, Some(app) if app.switch.is_some())
    }

    pub fn resumable(&self) -> bool {
        matches!(self.pause, Some(Pause::Until(_) | Pause::UntilResumed))
    }

    pub fn power_paused(&self) -> bool {
        self.pause == Some(Pause::BatterySaver)
    }
}

pub fn menu_line(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut shown: String = flat.chars().take(MENU_TEXT_CHARS).collect();
    if flat.chars().count() > MENU_TEXT_CHARS {
        shown.push('\u{2026}');
    }
    shown
}

pub fn auto_paused_label(app: &str, apps: &AppCatalog) -> String {
    format!(
        "Paused in {} (ignored) \u{2014} Resume",
        menu_line(&apps.display_name(app))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_item_names_the_app_and_arms_for_any_app_the_user_can_change() {
        let mut view = TrayView::default();
        assert_eq!(view.app_label(), "Turn off in this app");
        assert!(!view.can_change_app());
        for (access, label, armed) in [
            (Access::On, "Turn off in Slack", true),
            (Access::OptedIn, "Turn off in Slack", true),
            (Access::OffByDefault, "Allow Pith in Slack", true),
            (Access::Off, "Turned off in Slack", false),
        ] {
            view.foreground = Some(ForegroundApp {
                name: "Slack".into(),
                access,
                switch: (access != Access::Off).then(|| Setting::Block("Slack".into())),
                paused_until: None,
            });
            assert_eq!(view.app_label(), label);
            assert_eq!(view.can_change_app(), armed);
        }
    }

    #[test]
    fn the_memory_item_names_when_the_pause_ends_and_resumes_it() {
        let mut view = TrayView::default();
        assert_eq!(view.memory_resume_label(), RESUME_MEMORY_LABEL);
        assert!(!view.memory_resumable());
        view.memory = true;
        assert!(!view.memory_resumable());
        for (pause, label) in [
            (
                Pause::Until("14:35".into()),
                "Memory paused until 14:35 \u{2014} Resume",
            ),
            (Pause::UntilResumed, "Memory paused \u{2014} Resume"),
        ] {
            view.memory_pause = Some(pause);
            assert_eq!(view.memory_resume_label(), label);
            assert!(view.memory_resumable());
        }
        view.memory = false;
        assert!(!view.memory_resumable());
    }

    #[test]
    fn forget_labels_say_what_each_choice_does() {
        let choice = ForgetChoice {
            label: "from Teams: Chat | Priya".into(),
            app: "Teams".into(),
        };
        assert_eq!(FORGET_ITEM_LABEL, "Forget this item");
        assert_eq!(
            choice.app_label(),
            "Forget everything from Teams and stop remembering it"
        );
        let wild = ForgetChoice {
            label: String::new(),
            app: "R&D\n  tool".into(),
        };
        assert_eq!(
            wild.app_label(),
            "Forget everything from R&D tool and stop remembering it"
        );
    }

    #[test]
    fn the_forget_menu_is_armed_only_while_there_is_a_choice() {
        let mut view = TrayView::default();
        assert!(!view.can_forget());
        view.forget = Some(ForgetChoice {
            label: "from Teams".into(),
            app: "Teams".into(),
        });
        assert!(view.can_forget());
    }

    #[test]
    fn menu_line_flattens_long_multiline_text() {
        assert_eq!(menu_line("a\n  |\n1 | b\tc"), "a | 1 | b c");
        let long = "x".repeat(300);
        assert_eq!(menu_line(&long).chars().count(), MENU_TEXT_CHARS + 1);
        assert!(menu_line(&long).ends_with('\u{2026}'));
    }
}
