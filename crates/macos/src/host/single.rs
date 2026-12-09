use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use pith_core::{TrayCommand, log};
use pith_shell::{Inbound, Inbox};

const OPEN: &str = "open";

pub struct Instance {
    _listener: UnixListener,
}

fn serve(listener: &UnixListener, inbox: Inbox) {
    let Ok(listener) = listener.try_clone() else {
        log("single instance: the socket could not be shared, running alone");
        return;
    };
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            if BufReader::new(stream).read_line(&mut line).is_ok() && line.trim() == OPEN {
                inbox.post(Inbound::Command(TrayCommand::Open));
            }
        }
    });
}

pub fn single_instance(socket: &Path, inbox: Inbox) -> std::io::Result<Option<Instance>> {
    if let Ok(mut running) = UnixStream::connect(socket) {
        writeln!(running, "{OPEN}")?;
        return Ok(None);
    }
    if let Some(directory) = socket.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    serve(&listener, inbox);
    Ok(Some(Instance {
        _listener: listener,
    }))
}
