#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Global {
    pub interface: String,
    pub version: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requirement {
    pub interface: &'static str,
    pub version: u32,
    pub purpose: &'static str,
}

pub fn unmet<'a>(globals: &[Global], requirements: &'a [Requirement]) -> Vec<&'a Requirement> {
    requirements
        .iter()
        .filter(|need| {
            !globals
                .iter()
                .any(|global| global.interface == need.interface && global.version >= need.version)
        })
        .collect()
}

pub fn refusal(compositor: &str, unmet: &[&Requirement]) -> Option<String> {
    if unmet.is_empty() {
        return None;
    }
    let lacking = unmet
        .iter()
        .map(|need| format!("{} (to {})", need.interface, need.purpose))
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!(
        "Pith cannot run on {compositor} because it does not offer {lacking}. Use an X11 session or a compositor that has them, such as KDE Plasma, sway or Hyprland. See the Linux section of the README."
    ))
}
