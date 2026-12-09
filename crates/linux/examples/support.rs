#[cfg(target_os = "linux")]
fn main() {
    match pith_linux::unsupported_session() {
        Some(reason) => println!("{reason}"),
        None => println!("supported"),
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}
