use pith_shell::{Capture, Frames, Monitors, Paster, Presenter};

pub(crate) struct Backend {
    pub presenter: Box<dyn Presenter>,
    pub capture: Capture,
    pub paster: Option<Box<dyn Paster>>,
    pub monitors: Box<dyn Monitors + Send>,
    pub frames: Option<Box<dyn Frames + Send>>,
}
