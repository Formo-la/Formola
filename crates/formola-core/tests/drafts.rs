#![forbid(unsafe_code)]
use formola_core::draft::{Evidence, MAX_CHECKPOINT, transition};
use serde_json::{Value, json};

fn id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}
fn owner() -> Value {
    json!({"workspace":id(1),"incarnation":id(2),"device":id(3),"person":id(4)})
}
fn issue() -> Value {
    json!({"issue":id(5),"revision":id(6),"title":"Initial","life":"live","conflicts":[],"body":"Body"})
}
fn call(
    action: Value,
    data: Option<&[u8]>,
    n: u32,
) -> Result<(Value, Option<Vec<u8>>), formola_core::Error> {
    let mut req = json!({"v":1,"issue":id(5),"incarnation":id(2)});
    req.as_object_mut()
        .unwrap()
        .extend(action.as_object().unwrap().clone());
    transition(
        &req,
        data,
        &id(n),
        Evidence {
            owner: &owner(),
            issue: &issue(),
            receipt: None,
        },
    )
}
fn input() -> Value {
    json!({"action":"input","base":id(6),"generation":null,"field":"body","text":"A\r\nB","composing":false,"editedAt":"12"})
}

#[test]
fn session_strict_routing_and_checkpoint_integrity() {
    let mut first = input();
    first["base"] = json!(id(99));
    assert_eq!(call(first, None, 7).unwrap_err().code(), "stale");
    let (view, data) = call(input(), None, 7).unwrap();
    let mut data = data.unwrap();
    let previous = Some(data.as_slice());
    assert_eq!(view["draft"]["body"], "A\r\nB");
    assert_eq!(
        call(json!({"action":"read"}), previous, 8).unwrap(),
        (view, None)
    );
    for command in [
        json!({"action":"read","extra":null}),
        json!({"action":"escape","field":"bogus","generation":id(7)}),
        json!({"action":"rejected","op":id(44),"generation":id(7)}),
        json!({"action":"submit","field":"body","trigger":"pause","now":"002012","op":id(8),"generation":id(7)}),
        json!({"action":"read","v":2}),
        input(),
    ] {
        assert!(call(command, previous, 8).is_err());
    }
    let other = json!({"v":1,"issue":id(5),"incarnation":id(2),"action":"read"});
    for key in ["workspace", "device", "person"] {
        let mut swapped = owner();
        swapped[key] = json!(id(42));
        let result = transition(
            &other,
            previous,
            &id(8),
            Evidence {
                owner: &swapped,
                issue: &issue(),
                receipt: None,
            },
        );
        assert_eq!(result.unwrap_err().code(), "denied");
    }
    for i in [0, 31, 32, data.len() - 1] {
        data[i] ^= 1;
        assert_eq!(
            call(json!({"action":"read"}), Some(&data), 8)
                .unwrap_err()
                .code(),
            "storage"
        );
        data[i] ^= 1;
    }
    for bad in [&[][..], &[0; 31], &vec![0; MAX_CHECKPOINT + 1]] {
        assert_eq!(
            call(json!({"action":"read"}), Some(bad), 8)
                .unwrap_err()
                .code(),
            "storage"
        );
    }
}

#[test]
fn pause_boundaries_ime_field_escape_and_pending_recovery() {
    let (_, mut data) = call(input(), None, 7).unwrap();
    for (n, trigger, now) in [
        (7, "enter", "12"),
        (8, "pause", "2011"),
        (9, "pause", "2012"),
    ] {
        let (view, next) = call(
            json!({"action":"submit","generation":id(n),"trigger":trigger,"now":now,
                              "field":"body","op":id(20)}),
            data.as_deref(),
            n + 1,
        )
        .unwrap();
        assert_eq!(view["draft"]["pending"].is_null(), n != 9);
        data = next;
    }
    let (sent,next)=call(json!({"action":"submit","generation":id(10),"trigger":"close","now":"4000","field":"body","op":id(21)}),data.as_deref(),11).unwrap();
    assert!(next.is_none());
    assert_eq!(sent["draft"]["pending"]["patch"]["body"], "A\nB");
    assert_eq!(sent["draft"]["pending"]["op"], id(20));
    let (view, data) = call(
        json!({"action":"escape","field":"body","generation":id(10)}),
        data.as_deref(),
        11,
    )
    .unwrap();
    assert_eq!(view["draft"]["body"], "Body");
    assert_eq!(view["draft"]["settled"], false);
    assert_eq!(
        call(
            json!({"action":"discard","generation":id(11)}),
            data.as_deref(),
            12
        )
        .unwrap_err()
        .code(),
        "conflict"
    );
    let (view, _) = call(
        json!({"action":"rejected","generation":id(11),"op":id(20)}),
        data.as_deref(),
        12,
    )
    .unwrap();
    assert_eq!(view["draft"]["body"], "Body");
    assert_eq!(view["draft"]["settled"], true);
}

#[test]
fn invalid_text_is_recoverable_without_making_it_dispatchable() {
    let mut text = input();
    text["text"] = json!("\u{1b}escape");
    let (view, data) = call(text, None, 7).unwrap();
    let submit = json!({"action":"submit","field":"body","generation":id(7),"trigger":"close","now":"12","op":id(12)});
    assert_eq!(
        call(submit, data.as_deref(), 8).unwrap_err().code(),
        "invalid"
    );
    assert_eq!(
        call(json!({"action":"read"}), data.as_deref(), 8)
            .unwrap()
            .0,
        view
    );
    let mut huge = input();
    huge["text"] = json!("x".repeat(256 * 1024));
    assert_eq!(call(huge, None, 7).unwrap_err().code(), "limit");
}
