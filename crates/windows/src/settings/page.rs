#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    General,
    Shortcuts,
    Apps,
    Model,
    About,
    Privacy,
}

impl Page {
    pub const ALL: [Self; 7] = [
        Self::Home,
        Self::General,
        Self::Shortcuts,
        Self::Apps,
        Self::Model,
        Self::About,
        Self::Privacy,
    ];

    pub fn icon(self) -> char {
        match self {
            Self::Home => '\u{E80F}',
            Self::General => '\u{E713}',
            Self::Shortcuts => '\u{E765}',
            Self::Apps => '\u{E71D}',
            Self::Model => '\u{E950}',
            Self::About => '\u{E77B}',
            Self::Privacy => '\u{EA18}',
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::General => "General",
            Self::Shortcuts => "Shortcuts",
            Self::Apps => "Apps",
            Self::Model => "Model",
            Self::About => "About you",
            Self::Privacy => "Privacy & data",
        }
    }
}
