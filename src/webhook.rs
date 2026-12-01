//! Verifying Monitor webhook deliveries.
//!
//! Octen signs each delivery: `X-Octen-Signature` is `sha256=` followed by the lower-case hex
//! HMAC-SHA256 of `X-Octen-Timestamp`, a `.`, and the raw request body, keyed with the decoded
//! signing secret. Verify the body exactly as received, before decoding it.
//!
//! ```
//! use std::time::Duration;
//! use octen::webhook::{self, HeaderMap};
//!
//! fn handle(body: &[u8], headers: &HeaderMap, secret: &str) -> u16 {
//!     match webhook::verify(body, headers, secret, webhook::DEFAULT_TOLERANCE) {
//!         Ok(()) => 204, // decode body as octen::MonitorWebhookPayload, deduplicate on (monitor_id, run_id)
//!         Err(_) => 401,
//!     }
//! }
//! # let _ = handle(b"{}", &HeaderMap::new(), "octen_whsec_x");
//! ```

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use sha2::Sha256;

pub use reqwest::header::HeaderMap;

/// The documented tolerance between `X-Octen-Timestamp` and the current time.
pub const DEFAULT_TOLERANCE: Duration = Duration::from_secs(300);

const SECRET_PREFIX: &str = "octen_whsec_";
const SECRET_LENGTH: usize = 52; // base32hex characters for a 32-byte key
const SIGNATURE_HEADER: &str = "x-octen-signature";
const TIMESTAMP_HEADER: &str = "x-octen-timestamp";

/// Why a delivery failed verification. No variant carries the secret; answer such a delivery
/// with a 4xx and do not process it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum WebhookError {
    /// A required header is missing.
    #[error("octen: webhook verification failed: missing {0} header")]
    MissingHeader(&'static str),
    /// A header is not in the documented format.
    #[error("octen: webhook verification failed: malformed {0} header")]
    MalformedHeader(&'static str),
    /// The timestamp is further from the current time than the tolerance.
    #[error("octen: webhook verification failed: X-Octen-Timestamp is outside the tolerance")]
    TimestampOutOfTolerance,
    /// The signature does not match the body and timestamp.
    #[error("octen: webhook verification failed: signature does not match")]
    SignatureMismatch,
    /// The secret is not an Octen webhook signing secret (`octen_whsec_` and 52 base32hex characters).
    #[error("octen: webhook verification failed: the secret is not a valid Octen webhook secret")]
    InvalidSecret,
}

/// Checks that `body` was signed with `secret` and that its timestamp is within `tolerance` of
/// now. `body` is the raw request body; header names match in any case.
pub fn verify(
    body: &[u8],
    headers: &HeaderMap,
    secret: &str,
    tolerance: Duration,
) -> Result<(), WebhookError> {
    verify_at(body, headers, secret, tolerance, SystemTime::now())
}

/// [`verify`] with the current time given, for tests.
pub fn verify_at(
    body: &[u8],
    headers: &HeaderMap,
    secret: &str,
    tolerance: Duration,
    now: SystemTime,
) -> Result<(), WebhookError> {
    let key = decode_secret(secret)?;
    let signature = header(headers, SIGNATURE_HEADER, "X-Octen-Signature")?;
    let timestamp = header(headers, TIMESTAMP_HEADER, "X-Octen-Timestamp")?;
    if timestamp.is_empty()
        || timestamp.len() > 12
        || !timestamp.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(WebhookError::MalformedHeader("X-Octen-Timestamp"));
    }
    // checked_add: on Windows a 12-digit timestamp can be beyond what SystemTime holds.
    let sent = timestamp
        .parse()
        .ok()
        .and_then(|secs| UNIX_EPOCH.checked_add(Duration::from_secs(secs)))
        .ok_or(WebhookError::TimestampOutOfTolerance)?;
    // Compare instants without subtracting, so far-off timestamps can't overflow into a pass.
    let gap = now.duration_since(sent).unwrap_or_else(|e| e.duration());
    if gap > tolerance {
        return Err(WebhookError::TimestampOutOfTolerance);
    }
    let given = signature
        .strip_prefix("sha256=")
        .and_then(decode_lower_hex)
        .ok_or(WebhookError::MalformedHeader("X-Octen-Signature"))?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("HMAC takes any key length");
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    // verify_slice compares in constant time.
    mac.verify_slice(&given)
        .map_err(|_| WebhookError::SignatureMismatch)
}

fn header<'a>(
    headers: &'a HeaderMap,
    name: &'static str,
    display: &'static str,
) -> Result<&'a str, WebhookError> {
    let value = headers
        .get(name)
        .ok_or(WebhookError::MissingHeader(display))?;
    value
        .to_str()
        .map_err(|_| WebhookError::MalformedHeader(display))
}

/// Decodes the base32hex part of the secret (RFC 4648 `0-9A-V`, no padding) into the 32-byte key.
fn decode_secret(secret: &str) -> Result<Vec<u8>, WebhookError> {
    let encoded = secret
        .strip_prefix(SECRET_PREFIX)
        .ok_or(WebhookError::InvalidSecret)?;
    if encoded.len() != SECRET_LENGTH {
        return Err(WebhookError::InvalidSecret);
    }
    let mut key = Vec::with_capacity(32);
    let (mut bits, mut count) = (0u32, 0u32);
    for c in encoded.bytes() {
        let v = match c {
            b'0'..=b'9' => c - b'0',
            b'A'..=b'V' => c - b'A' + 10,
            _ => return Err(WebhookError::InvalidSecret),
        };
        bits = (bits << 5) | u32::from(v);
        count += 5;
        if count >= 8 {
            count -= 8;
            key.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    if key.len() != 32 {
        return Err(WebhookError::InvalidSecret);
    }
    Ok(key)
}

/// 64 lower-case hex digits, the documented form of the signature.
fn decode_lower_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() != 64 {
        return None;
    }
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    s.as_bytes()
        .chunks(2)
        .map(|p| Some((digit(p[0])? << 4) | digit(p[1])?))
        .collect()
}
