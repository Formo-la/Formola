#![forbid(unsafe_code)]
//! Synthetic interoperability probe. Cannot locate any workspace.
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    std::process::exit(formola_powers::run(&args, |_| None));
}
