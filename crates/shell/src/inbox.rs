use std::sync::mpsc::{Receiver, Sender, channel};

use pith_core::{CheckOrigin, Completion, TrayCommand};
use pith_infer::{Stage, UpdateCheck};

use crate::fault::Fault;
use crate::field::Report;
use crate::host::TrayPanel;
use crate::input::Stroke;

pub enum Inbound {
    Report(Result<Report, Fault>),
    Done(u64, Result<Completion, String>),
    Ready(Result<String, String>),
    Preparing(Stage),
    Command(TrayCommand),
    Tray(Box<dyn TrayPanel + Send>),
    NoTray,
    Key(Stroke),
    Failed(Fault),
    Unpasted,
    Update(UpdateCheck, CheckOrigin),
    Quit,
}

#[derive(Clone)]
pub struct Inbox(Sender<Inbound>);

impl Inbox {
    pub fn channel() -> (Self, Receiver<Inbound>) {
        let (sender, receiver) = channel();
        (Self(sender), receiver)
    }

    pub fn post(&self, message: Inbound) {
        let _ = self.0.send(message);
    }
}
