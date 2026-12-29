//! A person's keys in one team, and the two things done with them: signing and sealing.
//!
//! Nothing here is home-made. Signatures are Ed25519, shared keys X25519 through HKDF-SHA-256, and
//! sealing is XChaCha20-Poly1305 with a random nonce, each from a library written for it.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

pub type Key = [u8; 32];
/// A key that is wiped from memory when it is let go.
pub type Secret = Zeroizing<Key>;
/// A team is named by this much of the hash of its owner's signing key.
pub type TeamId = [u8; 16];

pub const SIGNATURE: usize = 64;
const NONCE: usize = 24;

pub struct Keys {
    sign: SigningKey,
    seal: StaticSecret,
}

/// What the others know a person by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Public {
    pub sign: Key,
    pub seal: Key,
}

impl Keys {
    /// One seed per computer gives different keys in every team, so a record made for one team
    /// means nothing in another. `team` is what tells this team from the person's others.
    pub fn in_team(seed: &Key, team: &[u8]) -> Keys {
        let mine = derive(seed, team, b"pelta team 1");
        Keys {
            sign: SigningKey::from_bytes(&derive(&*mine, &[], b"pelta sign 1")),
            seal: StaticSecret::from(*derive(&*mine, &[], b"pelta seal 1")),
        }
    }

    pub fn public(&self) -> Public {
        Public {
            sign: self.sign.verifying_key().to_bytes(),
            seal: PublicKey::from(&self.seal).to_bytes(),
        }
    }

    pub fn sign(&self, message: &[u8]) -> [u8; SIGNATURE] {
        self.sign.sign(message).to_bytes()
    }

    /// The key this person shares with one other, for one purpose. Both public keys go into it
    /// as they were written, so that no other spelling of a key leads to the same one. `None`
    /// for a key that would give every pair the same result.
    pub fn shared_with(&self, theirs: &Key, purpose: &[u8]) -> Option<Secret> {
        let shared = self.seal.diffie_hellman(&PublicKey::from(*theirs));
        let mine = PublicKey::from(&self.seal).to_bytes();
        let (first, second) = if mine <= *theirs {
            (mine, *theirs)
        } else {
            (*theirs, mine)
        };
        shared
            .was_contributory()
            .then(|| derive(shared.as_bytes(), &[], &[purpose, &first, &second].concat()))
    }
}

pub fn is_signed_by(signer: &Key, message: &[u8], signature: &[u8; SIGNATURE]) -> bool {
    VerifyingKey::from_bytes(signer).is_ok_and(|key| {
        key.verify_strict(message, &Signature::from_bytes(signature))
            .is_ok()
    })
}

pub fn team_of(owner: &Key) -> TeamId {
    let mut team = TeamId::default();
    team.copy_from_slice(&Sha256::digest(owner)[..16]);
    team
}

/// One key made from another, for one purpose only.
pub fn derive(secret: &[u8], salt: &[u8], purpose: &[u8]) -> Secret {
    let mut key = Secret::default();
    Hkdf::<Sha256>::new(Some(salt), secret)
        .expand(purpose, &mut *key)
        .expect("a key is a length HKDF can give");
    key
}

/// Seals `plain` so that it opens only with `key` and only where `bound_to` is the same again.
pub fn seal(key: &Key, bound_to: &[u8], plain: &[u8]) -> Result<Vec<u8>, String> {
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut nonce)
        .map_err(|e| format!("the operating system gave no random numbers: {e}"))?;
    let sealed = XChaCha20Poly1305::new(key.into())
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: plain,
                aad: bound_to,
            },
        )
        .map_err(|_| "could not seal".to_string())?;
    Ok([&nonce[..], &sealed].concat())
}

pub fn unseal(key: &Key, bound_to: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, sealed) = sealed.split_at_checked(NONCE)?;
    let nonce: [u8; NONCE] = nonce.try_into().ok()?;
    XChaCha20Poly1305::new(key.into())
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: sealed,
                aad: bound_to,
            },
        )
        .ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

pub fn unhex_exact<const N: usize>(text: &str) -> Option<[u8; N]> {
    unhex(text)?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(seed: u8) -> Keys {
        Keys::in_team(&[seed; 32], b"team")
    }

    #[test]
    fn a_seed_gives_other_keys_in_every_team() {
        let seed = [7; 32];
        let here = Keys::in_team(&seed, b"one").public();
        assert_eq!(here, Keys::in_team(&seed, b"one").public());
        let there = Keys::in_team(&seed, b"two").public();
        assert_ne!(here.sign, there.sign);
        assert_ne!(here.seal, there.seal);
    }

    #[test]
    fn a_signature_holds_for_its_signer_and_its_message_only() {
        let (ana, ben) = (keys(1), keys(2));
        let signature = ana.sign(b"hello");
        assert!(is_signed_by(&ana.public().sign, b"hello", &signature));
        assert!(!is_signed_by(&ana.public().sign, b"hullo", &signature));
        assert!(!is_signed_by(&ben.public().sign, b"hello", &signature));
        assert!(!is_signed_by(&[0; 32], b"hello", &signature));
    }

    #[test]
    fn two_people_share_a_key_nobody_else_has() {
        let (ana, ben, eve) = (keys(1), keys(2), keys(3));
        let ours = ana.shared_with(&ben.public().seal, b"text").unwrap();
        assert_eq!(ben.shared_with(&ana.public().seal, b"text").unwrap(), ours);
        assert_ne!(eve.shared_with(&ana.public().seal, b"text").unwrap(), ours);
        assert_ne!(ana.shared_with(&ben.public().seal, b"wrap").unwrap(), ours);
        assert!(ana.shared_with(&[0; 32], b"text").is_none());
    }

    #[test]
    fn what_is_sealed_opens_only_as_it_was_sealed() {
        let key = [9; 32];
        let sealed = seal(&key, b"for ben, round 1", b"run the tests").unwrap();
        assert_eq!(
            unseal(&key, b"for ben, round 1", &sealed).unwrap(),
            b"run the tests"
        );
        assert_eq!(unseal(&key, b"for ben, round 2", &sealed), None);
        assert_eq!(unseal(&[8; 32], b"for ben, round 1", &sealed), None);
        let mut changed = sealed.clone();
        *changed.last_mut().unwrap() ^= 1;
        assert_eq!(unseal(&key, b"for ben, round 1", &changed), None);
        assert_eq!(unseal(&key, b"for ben, round 1", &sealed[..10]), None);
        assert_ne!(
            seal(&key, b"", b"same").unwrap(),
            seal(&key, b"", b"same").unwrap()
        );
    }

    #[test]
    fn hex_reads_back_and_refuses_what_is_not_hex() {
        assert_eq!(unhex(&hex(&[0, 255, 16])).unwrap(), [0, 255, 16]);
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
        assert_eq!(unhex("+f"), None);
        assert_eq!(unhex_exact::<2>("0011"), Some([0, 17]));
        assert_eq!(unhex_exact::<2>("001122"), None);
    }
}
