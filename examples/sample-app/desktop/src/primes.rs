//! `Primes`, a native module of the app's own: work that is too slow for
//! JavaScript's thread, done on another one. index.desktop-platform.js calls
//! it (`dev/platform-check.mjs`).

use rngpu_shell::native_module::serde_json::{json, Value};
use rngpu_shell::native_module::{Host, Module};

/// How often `count` reports how far it is.
const STEPS: u32 = 4;

fn is_prime(n: u32) -> bool {
    n >= 2
        && (2..)
            .take_while(|d| u64::from(*d).pow(2) <= u64::from(n))
            .all(|d| !n.is_multiple_of(d))
}

fn limit(args: &[Value]) -> Result<u32, String> {
    args.first()
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "expected a whole number".into())
}

pub fn module(host: &Host) -> Module {
    let host = host.clone();
    Module::new()
        .constant("smallest", 2)
        .method("isPrime", |args| Ok(json!(is_prime(limit(args)?))))
        // The primes below a number, with `primesProgress` events on the way.
        .promise("count", move |args, promise| {
            let limit = match limit(args) {
                Ok(limit) => limit,
                Err(e) => return promise.reject(e),
            };
            let host = host.clone();
            std::thread::spawn(move || {
                let mut found = 0;
                for step in 0..STEPS {
                    let bound =
                        |step| (u64::from(limit) * u64::from(step) / u64::from(STEPS)) as u32;
                    found += (bound(step)..bound(step + 1))
                        .filter(|n| is_prime(*n))
                        .count();
                    host.emit("primesProgress", json!({ "done": step + 1, "of": STEPS }));
                }
                promise.resolve(found);
            });
        })
}

#[cfg(test)]
mod tests {
    use super::is_prime;

    #[test]
    fn small_primes() {
        let primes: Vec<u32> = (0..30).filter(|n| is_prime(*n)).collect();
        assert_eq!(primes, [2, 3, 5, 7, 11, 13, 17, 19, 23, 29]);
    }
}
