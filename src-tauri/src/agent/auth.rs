//! Mutual HMAC-SHA256 challenge-response that opens every agent WebSocket.
//!
//! Each side proves it knows the shared token without sending it. The role label and
//! both nonces are bound into each MAC, so a proof cannot be reflected or replayed.

use crate::error::{AxisError, Result};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

pub const NONCE_LEN: usize = 32;
pub const MAC_LEN: usize = 32;
const TOKEN_LEN: usize = 32;

pub type Nonce = [u8; NONCE_LEN];

/// Which side of the handshake a proof comes from.
#[derive(Clone, Copy, Debug)]
pub enum Role {
    Agent,
    App,
}

impl Role {
    const fn label(self) -> &'static [u8] {
        match self {
            Self::Agent => b"axis-agent",
            Self::App => b"axis-app",
        }
    }
}

/// The shared secret, held as a keyed HMAC.
#[derive(Clone)]
pub struct Token(Hmac<Sha256>);

impl Token {
    /// Parse the hex token file contents; surrounding whitespace is ignored.
    pub fn parse(text: &str) -> Result<Self> {
        let bytes = hex::decode(text.trim())
            .map_err(|e| AxisError::Other(format!("Agent token is not hex: {e}")))?;
        if bytes.len() != TOKEN_LEN {
            return Err(AxisError::Other(format!(
                "Agent token must be {TOKEN_LEN} bytes, got {}",
                bytes.len()
            )));
        }
        Hmac::new_from_slice(&bytes)
            .map(Self)
            .map_err(|e| AxisError::Other(format!("Invalid agent token: {e}")))
    }

    fn mac(&self, role: Role, nonce_app: &Nonce, nonce_agent: &Nonce) -> Hmac<Sha256> {
        let mut mac = self.0.clone();
        mac.update(role.label());
        mac.update(nonce_app);
        mac.update(nonce_agent);
        mac
    }

    /// `HMAC(token, label ‖ nonce_app ‖ nonce_agent)` for `role`.
    pub fn proof(&self, role: Role, nonce_app: &Nonce, nonce_agent: &Nonce) -> [u8; MAC_LEN] {
        self.mac(role, nonce_app, nonce_agent)
            .finalize()
            .into_bytes()
            .into()
    }

    /// Check the peer's proof in constant time.
    pub fn verify(&self, role: Role, nonce_app: &Nonce, nonce_agent: &Nonce, proof: &[u8]) -> bool {
        self.mac(role, nonce_app, nonce_agent)
            .verify_slice(proof)
            .is_ok()
    }
}

/// A fresh random nonce from the thread-local CSPRNG.
pub fn new_nonce() -> Nonce {
    rand::random()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    fn token() -> Token {
        Token::parse(TOKEN_HEX).expect("valid token")
    }

    fn nonces() -> (Nonce, Nonce) {
        let mut app = [0u8; NONCE_LEN];
        let mut agent = [0u8; NONCE_LEN];
        for i in 0..NONCE_LEN {
            app[i] = u8::try_from(32 + i).expect("fits in u8");
            agent[i] = u8::try_from(64 + i).expect("fits in u8");
        }
        (app, agent)
    }

    #[test]
    fn proofs_match_independent_hmac() {
        // Computed with Python's hmac module for the token and nonces above.
        let (app, agent) = nonces();
        assert_eq!(
            hex::encode(token().proof(Role::Agent, &app, &agent)),
            "5323e437f081ffe13e4248aef77d29e0c07b4afa52b5808826e402576a025304"
        );
        assert_eq!(
            hex::encode(token().proof(Role::App, &app, &agent)),
            "78fd1c7b76e859df21c035aa7ed2f592e288cdeb97bedbb9c24d92625980149a"
        );
    }

    #[test]
    fn proof_verifies_for_same_role_token_and_nonces() {
        let (app, agent) = (new_nonce(), new_nonce());
        for role in [Role::Agent, Role::App] {
            let proof = token().proof(role, &app, &agent);
            assert!(token().verify(role, &app, &agent, &proof));
        }
    }

    #[test]
    fn proof_fails_with_other_token() {
        let (app, agent) = nonces();
        let other = Token::parse(&"ab".repeat(TOKEN_LEN)).expect("valid token");
        let proof = other.proof(Role::App, &app, &agent);
        assert!(!token().verify(Role::App, &app, &agent, &proof));
    }

    #[test]
    fn agent_proof_is_not_an_app_proof() {
        let (app, agent) = nonces();
        let proof = token().proof(Role::Agent, &app, &agent);
        assert!(!token().verify(Role::App, &app, &agent, &proof));
    }

    #[test]
    fn proof_binds_nonce_order() {
        let (app, agent) = nonces();
        let proof = token().proof(Role::App, &app, &agent);
        assert!(!token().verify(Role::App, &agent, &app, &proof));
    }

    #[test]
    fn truncated_proof_fails() {
        let (app, agent) = nonces();
        let proof = token().proof(Role::App, &app, &agent);
        assert!(!token().verify(Role::App, &app, &agent, &proof[..MAC_LEN - 1]));
        assert!(!token().verify(Role::App, &app, &agent, &[]));
    }

    #[test]
    fn parse_trims_and_rejects_bad_tokens() {
        let (app, agent) = nonces();
        let padded = Token::parse(&format!("  {TOKEN_HEX}\n")).expect("whitespace is trimmed");
        assert_eq!(
            padded.proof(Role::App, &app, &agent),
            token().proof(Role::App, &app, &agent)
        );

        for bad in ["zz", "abcd", &format!("{TOKEN_HEX}00"), ""] {
            let err = Token::parse(bad).err().expect("should reject");
            assert!(matches!(err, AxisError::Other(_)), "{bad}: {err}");
        }
    }

    #[test]
    fn nonces_differ() {
        assert_ne!(new_nonce(), new_nonce());
    }
}
