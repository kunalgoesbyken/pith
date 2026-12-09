#[cfg(target_os = "macos")]
fn main() {
    print!("{}", pith_macos::probe());
}

#[cfg(not(target_os = "macos"))]
fn main() {}
