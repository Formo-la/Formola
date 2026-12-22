//! What one person hands another over a conversation they already trust. The
//! whole pin never reaches a server, only a digest of its first half does.
use super::{pairing::Pairing, *};
use data_encoding::BASE32_NOPAD;

const VERSION: u8 = 1;
const LONGEST: usize = 1 + 32 + 32 + origin::MAX + 4;

/// Works once, for five minutes. A copied invitation carries everything. A
/// typed one is the pin alone, so the person enters the server themselves.
#[derive(Debug, PartialEq, Eq)]
pub struct Invitation {
    pub origin: Option<String>,
    pub handle: Option<String>,
    pub code: String,
}
fn seal(bytes: &[u8]) -> [u8; 4] {
    let digest = hash(bytes);
    [digest[0], digest[1], digest[2], digest[3]]
}
impl Invitation {
    /// Everything another device needs, safe to copy into a message to them.
    pub(crate) fn write(origin: &str, handle: &Hash, pin: &Hash) -> String {
        let mut bytes = vec![VERSION];
        bytes.extend(pin);
        bytes.extend(handle);
        bytes.extend(origin.as_bytes());
        let sum = seal(&bytes);
        bytes.extend(sum);
        BASE32_NOPAD.encode(&bytes)
    }
    /// Spaces, line breaks, hyphens and lower case all come from people. The
    /// rest must be exact.
    pub fn read(text: &str) -> Result<Self> {
        if text.len() > LONGEST * 4 {
            return Err(Error::Invalid);
        }
        let code = text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| c.to_ascii_uppercase())
            .collect::<String>();
        if code.len() == 52 {
            Pairing::reference(&code)?;
            return Ok(Self {
                origin: None,
                handle: None,
                code,
            });
        }
        let bytes = BASE32_NOPAD
            .decode(code.as_bytes())
            .map_err(|_| Error::Invalid)?;
        let (body, sum) = bytes.split_last_chunk::<4>().ok_or(Error::Invalid)?;
        if seal(body) != *sum {
            return Err(Error::Invalid);
        }
        let (version, body) = body.split_first().ok_or(Error::Invalid)?;
        if *version != VERSION {
            return Err(Error::Incompatible);
        }
        let (pin, body) = body.split_first_chunk::<32>().ok_or(Error::Invalid)?;
        let (handle, address) = body.split_first_chunk::<32>().ok_or(Error::Invalid)?;
        let address = std::str::from_utf8(address).map_err(|_| Error::Invalid)?;
        if normalize(address)? != address {
            return Err(Error::Invalid);
        }
        Ok(Self {
            origin: Some(address.into()),
            handle: Some(hex::encode(handle)),
            code: BASE32_NOPAD.encode(pin),
        })
    }
}

#[test]
fn copied_typed_and_damaged_invitations() -> Result<()> {
    let text = Invitation::write("https://sync.example.com/team", &[7; 32], &[9; 32]);
    let whole = Invitation::read(&text)?;
    assert_eq!(
        whole.origin.as_deref(),
        Some("https://sync.example.com/team")
    );
    assert_eq!(whole.handle, Some("07".repeat(32)));
    // Mail clients wrap lines. People type in groups and in lower case.
    let grouped = text
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap().to_lowercase())
        .collect::<Vec<_>>()
        .join(" \n");
    assert_eq!(Invitation::read(&grouped)?, whole);
    let typed = Invitation::read(&whole.code.to_lowercase())?;
    assert!(typed.origin.is_none() && typed.handle.is_none() && typed.code == whole.code);
    for i in 0..text.len() {
        let mut bad = text.clone().into_bytes();
        bad[i] = if bad[i] == b'A' { b'B' } else { b'A' };
        assert!(Invitation::read(std::str::from_utf8(&bad).unwrap()).is_err());
    }
    for bad in ["", "hello", "A", &text[8..], &"A".repeat(4000)] {
        assert!(Invitation::read(bad).is_err());
    }
    // An address nobody normalized never reaches the screen or the network.
    let odd = Invitation::write("https://SYNC.example.com", &[7; 32], &[9; 32]);
    assert_eq!(Invitation::read(&odd), Err(Error::Invalid));
    Ok(())
}
