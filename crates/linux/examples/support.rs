#[cfg(target_os = "linux")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("install") {
        match pith_linux::install_gnome_extension() {
            Ok(done) => println!("{done}"),
            Err(error) => println!("could not install: {error}"),
        }
        return;
    }
    match pith_linux::unsupported_session() {
        Some(reason) => println!("{reason}"),
        None => println!("supported"),
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}
