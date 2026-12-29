//! The envelope every published record travels in: who signed it, what kind it is, and the
//! signature over both and the body. Its size is looked at first, and nothing it says is taken
//! up before the signature holds: not its body, and not its word on which Pelta wrote it.

use super::keys::{is_signed_by, Key, Keys, SIGNATURE};

/// Larger than any honest record. Checked before anything else is looked at.
pub const LIMIT: usize = 256 * 1024;
const MAGIC: &[u8] = b"pelta";
const FORMAT: u8 = 1;
const HEAD: usize = MAGIC.len() + 2 + 32;

/// A signature for one kind of record says nothing about another kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Roster = 1,
    State = 2,
    Join = 3,
    Leave = 4,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Bad {
    TooLarge,
    NotARecord,
    /// Signed by this key with a newer Pelta than this one. Whether to believe that is up to
    /// whoever knows the key.
    Newer(Key),
    AnotherKind,
    Forged,
}

#[derive(PartialEq, Eq, Debug)]
pub struct Record<'a> {
    pub signer: Key,
    pub body: &'a [u8],
}

pub fn write(keys: &Keys, kind: Kind, body: &[u8]) -> Vec<u8> {
    let mut signed = Vec::with_capacity(HEAD + body.len());
    signed.extend_from_slice(MAGIC);
    signed.extend_from_slice(&[FORMAT, kind as u8]);
    signed.extend_from_slice(&keys.public().sign);
    signed.extend_from_slice(body);
    let signature = keys.sign(&signed);
    signed.splice(HEAD..HEAD, signature);
    signed
}

pub fn read(kind: Kind, bytes: &[u8]) -> Result<Record<'_>, Bad> {
    if bytes.len() > LIMIT {
        return Err(Bad::TooLarge);
    }
    let rest = bytes.strip_prefix(MAGIC).ok_or(Bad::NotARecord)?;
    let (&[format, its_kind], rest) = rest.split_first_chunk().ok_or(Bad::NotARecord)?;
    let (signer, rest) = rest.split_first_chunk::<32>().ok_or(Bad::NotARecord)?;
    let (signature, body) = rest
        .split_first_chunk::<SIGNATURE>()
        .ok_or(Bad::NotARecord)?;
    let signed = [&bytes[..HEAD], body].concat();
    if !is_signed_by(signer, &signed, signature) {
        return Err(Bad::Forged);
    }
    if format != FORMAT {
        return Err(Bad::Newer(*signer));
    }
    if its_kind != kind as u8 {
        return Err(Bad::AnotherKind);
    }
    Ok(Record {
        signer: *signer,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ana() -> Keys {
        Keys::in_team(&[1; 32], b"team")
    }

    #[test]
    fn a_record_reads_back_with_its_signer() {
        let bytes = write(&ana(), Kind::State, b"body");
        assert_eq!(
            read(Kind::State, &bytes),
            Ok(Record {
                signer: ana().public().sign,
                body: b"body"
            })
        );
    }

    #[test]
    fn a_record_that_was_touched_anywhere_is_refused() {
        let bytes = write(&ana(), Kind::State, b"body");
        for at in 0..bytes.len() {
            let mut changed = bytes.clone();
            changed[at] ^= 1;
            assert!(read(Kind::State, &changed).is_err(), "byte {at}");
        }
        assert_eq!(read(Kind::Roster, &bytes), Err(Bad::AnotherKind));
        for cut in 0..bytes.len() {
            assert!(read(Kind::State, &bytes[..cut]).is_err(), "cut at {cut}");
        }
    }

    #[test]
    fn another_signer_cannot_put_their_name_on_it() {
        let ben = Keys::in_team(&[2; 32], b"team");
        let mut bytes = write(&ben, Kind::State, b"body");
        bytes[MAGIC.len() + 2..HEAD].copy_from_slice(&ana().public().sign);
        assert_eq!(read(Kind::State, &bytes), Err(Bad::Forged));
    }

    #[test]
    fn only_its_signer_says_a_record_is_from_a_newer_pelta() {
        let mut claimed = write(&ana(), Kind::State, b"body");
        claimed[MAGIC.len()] = FORMAT + 1;
        assert_eq!(read(Kind::State, &claimed), Err(Bad::Forged));
        let mut signed = [
            MAGIC,
            &[FORMAT + 1, Kind::State as u8],
            &ana().public().sign,
            b"body",
        ]
        .concat();
        let signature = ana().sign(&signed);
        signed.splice(HEAD..HEAD, signature);
        assert_eq!(
            read(Kind::State, &signed),
            Err(Bad::Newer(ana().public().sign))
        );
    }

    #[test]
    fn a_record_too_large_or_not_one_at_all_says_so() {
        let large = write(&ana(), Kind::State, &vec![0; LIMIT]);
        assert_eq!(read(Kind::State, &large), Err(Bad::TooLarge));
        assert_eq!(read(Kind::State, b"not one"), Err(Bad::NotARecord));
    }
}
