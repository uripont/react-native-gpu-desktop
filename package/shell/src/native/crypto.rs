//! `RNGPUCrypto`: random bytes and digests, for the part of the Web Crypto
//! API that the prelude gives JavaScript as `crypto`. Bytes cross as base64.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use ring::digest::{digest, SHA1_FOR_LEGACY_USE_ONLY, SHA256, SHA384, SHA512};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::Value;

use super::{string_arg, Module};

/// What `crypto.getRandomValues` gives at most.
const MAX_RANDOM: u64 = 65_536;

pub(super) fn module() -> Module {
    Module::new()
        .method("randomBytes", |args| {
            let len = args
                .first()
                .and_then(Value::as_u64)
                .filter(|len| *len <= MAX_RANDOM)
                .ok_or("the length must be a number up to 65536")?;
            let mut bytes = vec![0; len as usize];
            SystemRandom::new()
                .fill(&mut bytes)
                .map_err(|_| "the system gave no random bytes")?;
            Ok(BASE64.encode(bytes).into())
        })
        .method("digest", |args| {
            let algorithm = match string_arg(args, 0)? {
                "SHA-1" => &SHA1_FOR_LEGACY_USE_ONLY,
                "SHA-256" => &SHA256,
                "SHA-384" => &SHA384,
                "SHA-512" => &SHA512,
                other => return Err(format!("no digest algorithm {other:?}")),
            };
            let data = BASE64
                .decode(string_arg(args, 1)?)
                .map_err(|e| e.to_string())?;
            Ok(BASE64.encode(digest(algorithm, &data)).into())
        })
}

#[cfg(test)]
mod tests {
    use super::super::Modules;

    #[test]
    fn digests_and_random_bytes() {
        let modules = Modules::new();
        let call = |method, args| modules.call("RNGPUCrypto", method, args, 0);
        assert_eq!(
            call("digest", r#"["SHA-256","YWJj"]"#),
            Ok(Some(
                "\"ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=\"".into()
            )),
            "of \"abc\""
        );
        assert!(call("digest", r#"["MD5","YWJj"]"#).is_err());
        let random = || call("randomBytes", "[24]").unwrap().unwrap();
        assert_eq!(random().len(), 32 + 2);
        assert_ne!(random(), random());
        assert!(call("randomBytes", "[65537]").is_err());
    }
}
