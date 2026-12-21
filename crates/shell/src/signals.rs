use std::io;

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

use crate::inbox::{Inbound, Inbox};
use crate::quit::Quit;

pub fn forward_signals(inbox: &Inbox, quit: Option<&Quit>) -> io::Result<()> {
    let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM])?;
    let (inbox, quit) = (inbox.clone(), quit.cloned());
    std::thread::spawn(move || {
        for _ in signals.forever() {
            if let Some(quit) = &quit {
                quit.request();
            }
            inbox.post(Inbound::Quit);
        }
    });
    Ok(())
}
