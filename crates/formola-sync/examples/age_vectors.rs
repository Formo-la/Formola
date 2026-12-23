//! Check the pinned provider against public binary testkit fixtures in its
//! installed source archive. No network, file output, or live identities.
#![forbid(unsafe_code)]

use aws_lc_rs::digest::{SHA256, digest};
use std::{io::Read, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Supply the pinned age testkit fixture directory.");
        return ExitCode::FAILURE;
    };
    let names = [
        "hybrid",
        "hybrid_and_x25519",
        "hybrid_grease",
        "hybrid_bad_tag",
        "hybrid_currupted_enc_mlkem",
        "hybrid_currupted_enc_x25519",
        "hybrid_extra_argument",
        "hybrid_identity",
        "hybrid_long_file_key",
        "hybrid_long_share",
        "hybrid_low_order",
        "hybrid_no_match",
        "hybrid_not_canonical_body",
        "hybrid_not_canonical_enc",
        "hybrid_short_share",
        "hybrid_uppercase",
        "hybrid_x25519_arg",
    ];
    let mut valid = 0;
    for name in names {
        let mut bytes = Vec::new();
        if std::fs::File::open(dir.join(name))
            .and_then(|f| f.take(65537).read_to_end(&mut bytes))
            .is_err()
            || bytes.len() > 65536
        {
            eprintln!("Missing or oversized fixture {name}");
            return ExitCode::FAILURE;
        }
        match verify(&bytes) {
            Some(true) => valid += 1,
            Some(false) => {}
            None => {
                eprintln!("Unexpected result for {name}");
                return ExitCode::FAILURE;
            }
        }
    }
    println!(
        "{valid} matched payloads and {} rejected malformed or nonmatching inputs",
        names.len() - valid
    );
    if valid == 3 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
fn verify(bytes: &[u8]) -> Option<bool> {
    let cut = bytes.windows(2).position(|w| w == b"\n\n")?;
    let header = std::str::from_utf8(&bytes[..cut]).ok()?;
    let id = header
        .lines()
        .filter_map(|line| line.strip_prefix("identity: "))
        .find_map(|v| v.parse::<age::pq::Identity>().ok())?;
    let status = header
        .lines()
        .find_map(|line| line.strip_prefix("expect: "))?;
    match (status, age::decrypt(&id, &bytes[cut + 2..])) {
        ("success", Ok(plain)) => {
            let sha = header
                .lines()
                .find_map(|line| line.strip_prefix("payload: "))?;
            (hex::encode(digest(&SHA256, &plain)) == sha).then_some(true)
        }
        ("no match" | "header failure", Err(_)) => Some(false),
        _ => None,
    }
}
