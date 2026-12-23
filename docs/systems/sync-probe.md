# Reproduce the encrypted transfer measurement

This is a disposable test of [the Rust participants](../../crates/formola-sync/src/e2e.rs) at `988368dfb5be8265e6f4c3ec8f14ec408da060c2`. [The results](results.md) include failed targets. [The packet counts](runs/707f4bcad8ba743fff82481de87c585e008dbe3cd163f43c6e2cecb3d42e60af.json) exclude credentials and contents. Never run this against an installed workspace or a remote service.

From a private checkout run the following in a fresh shell with the pinned toolchain. The script appends only to the temporary source copy. The first three runs replace each body with 128 bytes. The fourth adds 128 bytes to the existing 512-byte field. The relay and fixture generator use release builds. The participants use an unoptimized test build. Remove the temporary directory after review.

```sh
set -eu
scratch=$(mktemp -d)
git archive 988368dfb5be8265e6f4c3ec8f14ec408da060c2 | tar -xf - -C "$scratch"
awk '/^```rust$/{emit=1;next} emit && /^```$/{exit} emit' docs/systems/sync-probe.md > "$scratch/tap.rs"
cd "$scratch"
sha256sum tap.rs
cat tap.rs >>crates/formola-sync/src/e2e.rs
unset CARGO_TARGET_DIR APPEND_128
cargo build --locked --release -p formola-store --example store_perf
cargo build --locked --release -p formola-self-host
export PROBE_SEED="$PWD/target/release/examples/store_perf"
export FORMOLA_SELF_HOST="$PWD/target/release/formola-self-host"
for trial in 1 2 3 4
do
  if test "$trial" = 4; then export APPEND_128=1; fi
  cargo test --locked -p formola-sync catch_up -- --nocapture
done
```

The tap forwards one complete HTTP/1.1 message at a time, adding 40 ms per leg plus the serialization time for a 10 Mbit/s link. It records route, status, request bytes, response bytes, request body, response body and the two trailing payload sizes after envelope parsing. It recognizes the fixed-length messages emitted in this test. It does not simulate TCP loss, packet headers, TLS transport, a second processor or a real provider. Separate setup from delta at `delta begins`. Both `applied` observations and the final `verified` time use microseconds from the reconnect trigger. Keep the confirmation reads within the measured interval. For the earlier diagnostic only, replace the denominator 10000000 with 10485760 before appending the code.

```rust
// Temporary instrumentation for synthetic loopback trials only.
fn relay_tap(port: u16) -> Relay {
    use std::io::{BufRead, BufReader, Read, Write};
    type Sock = BufReader<TcpStream>;
    fn message(from: &mut Sock, to: &mut Sock) -> Option<(String, usize, usize, usize)> {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            if from.read_until(b'\n', &mut bytes).ok()? == 0 {
                return None;
            }
            assert!(bytes.len() < 8192);
        }
        let header = std::str::from_utf8(&bytes).ok()?.to_lowercase();
        let method = header.split_whitespace().nth(1)?.to_owned();
        assert!(!header.contains("transfer-encoding"));
        let n = header
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .unwrap_or("0")
            .trim()
            .parse::<usize>()
            .ok()?;
        assert!(n <= 557060);
        let h = bytes.len();
        bytes.resize(h + n, 0);
        from.read_exact(&mut bytes[h..]).ok()?;
        let payload = if n >= 4 && (method.starts_with("/v1/") || method == "200") {
            let meta = u32::from_be_bytes(bytes[h..h + 4].try_into().unwrap()) as usize;
            n.checked_sub(4 + meta).unwrap_or(0)
        } else {
            0
        };
        std::thread::sleep(Duration::from_micros(
            40000 + 8000000 * (h + n) as u64 / 10000000,
        ));
        to.get_mut().write_all(&bytes).ok()?;
        Some((method, h + n, n, payload))
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for incoming in listener.incoming() {
            let mut client = BufReader::new(incoming.unwrap());
            std::thread::spawn(move || {
                let mut server = BufReader::new(TcpStream::connect(("127.0.0.1", port)).unwrap());
                while let Some((route, req, body, data)) = message(&mut client, &mut server) {
                    let (status, reply, rbody, rdata) = message(&mut server, &mut client).unwrap();
                    println!("packet {route} {status} {req} {reply} {body} {rbody} {data} {rdata}");
                }
            });
        }
    });
    Relay::loopback(local)
}

#[test]
fn catch_up() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, direct) = Server::start(dir.path());
    let relay = relay_tap(direct.origin().rsplit(':').next().unwrap().parse().unwrap());
    let db = dir.path().join("a.db");
    let w = Workspace::create(&db, "Core")?;
    let workspace = w.workspace().to_owned();
    drop(w);
    let out = Command::new(std::env::var_os("PROBE_SEED").unwrap())
        .arg("S")
        .arg(&db)
        .arg(&workspace)
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut a = Workspace::open(&db, &workspace)?;
    let (enroll, mut kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, None, None, &|| false)?)?;
    let (mut guest, mut b) = join.install(&dir.path().join("b.db"), &relay, guard(), &|| false)?;
    let key = |i: u32| format!("00000041-0000-4000-8000-{i:012x}");
    let mut bodies = Vec::new();
    let append = std::env::var_os("APPEND_128").is_some();
    for i in 1..=100 {
        let issue = key(i);
        let item = get(&mut a, &issue)?;
        let mut text = format!("{i:0128}");
        if append {
            text.insert_str(0, item["body"].as_str().unwrap())
        }
        a.call(
            "issue.update",
            &json!({"issue":issue,"op":id(),"incarnation":a.incarnation(),
            "expected":item["revision"],"patch":{"body":text}}),
            &|| false,
        )?;
        bodies.push(text);
    }
    assert_eq!(a.sync_pending()?, 100);
    println!("delta begins");
    let start = Instant::now();
    for (participant, w, event) in [
        (&mut owner, &mut a, Trigger::Reconnect),
        (&mut guest, &mut b, Trigger::Focus),
    ] {
        let mut runner = Triggers::default();
        runner.signal(event, 0);
        assert!(runner.begin(0));
        assert!(matches!(
            participant.sync(w, &relay, 30, false, &|| false)?,
            Outcome::Current {
                position: 100,
                generation: 2,
                ..
            }
        ));
        runner.finish(start.elapsed().as_millis() as u64);
        assert_eq!(runner.due(), None);
        assert_eq!(w.sync_pending()?, 0);
        println!("applied {}", start.elapsed().as_micros());
    }
    for (i, text) in bodies.iter().enumerate() {
        for w in [&mut a, &mut b] {
            assert_eq!(&get(w, &key(i as u32 + 1))?["body"], text);
        }
    }
    println!("verified {}", start.elapsed().as_micros());
    Ok(())
}
```
