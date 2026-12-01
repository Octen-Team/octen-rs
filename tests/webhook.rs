//! webhook::verify against the test data of the Monitor Webhooks docs ("Test Data").

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use octen::webhook::{self, HeaderMap, WebhookError};

struct Vector {
    secret: String,
    timestamp: String,
    signature: String,
    body: String,
}

// The body has no trailing newline.
fn vector() -> Vector {
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string("testdata/webhook_vector.json").unwrap())
            .unwrap();
    let s = |k: &str| v[k].as_str().unwrap().to_owned();
    Vector {
        secret: s("secret"),
        timestamp: s("timestamp"),
        signature: s("signature"),
        body: s("body"),
    }
}

fn headers(signature: &str, timestamp: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert("X-Octen-Signature", signature.parse().unwrap());
    h.insert("X-Octen-Timestamp", timestamp.parse().unwrap());
    h
}

fn at(v: &Vector, offset: i64) -> SystemTime {
    let t = UNIX_EPOCH + Duration::from_secs(v.timestamp.parse().unwrap());
    if offset >= 0 {
        t + Duration::from_secs(offset as u64)
    } else {
        t - Duration::from_secs(offset.unsigned_abs())
    }
}

const TOLERANCE: Duration = webhook::DEFAULT_TOLERANCE;

fn check(body: &str, h: &HeaderMap, secret: &str, now: SystemTime) -> Result<(), WebhookError> {
    webhook::verify_at(body.as_bytes(), h, secret, TOLERANCE, now)
}

// W8: no failure message carries the secret.
fn rejected(v: &Vector, r: Result<(), WebhookError>) -> WebhookError {
    let e = r.expect_err("verification should fail");
    let tail = &v.secret["octen_whsec_".len()..][..20];
    assert!(!e.to_string().contains(tail), "{e}");
    assert!(!format!("{e:?}").contains(tail), "{e:?}");
    e
}

#[test]
fn w1_docs_vector_passes() {
    let v = vector();
    check(
        &v.body,
        &headers(&v.signature, &v.timestamp),
        &v.secret,
        at(&v, 0),
    )
    .unwrap();
    assert_eq!(TOLERANCE, Duration::from_secs(300));
}

#[test]
fn w2_changed_body_fails() {
    let v = vector();
    let body = v.body.replacen("849", "848", 1);
    let e = rejected(
        &v,
        check(
            &body,
            &headers(&v.signature, &v.timestamp),
            &v.secret,
            at(&v, 0),
        ),
    );
    assert!(matches!(e, WebhookError::SignatureMismatch), "{e:?}");
}

#[test]
fn w3_timestamp_outside_tolerance_fails() {
    let v = vector();
    for offset in [301, -301] {
        let e = rejected(
            &v,
            check(
                &v.body,
                &headers(&v.signature, &v.timestamp),
                &v.secret,
                at(&v, offset),
            ),
        );
        assert!(
            matches!(e, WebhookError::TimestampOutOfTolerance),
            "{offset}: {e:?}"
        );
    }
    // The tolerance is the caller's; exactly at the edge passes.
    let h = headers(&v.signature, &v.timestamp);
    webhook::verify_at(
        v.body.as_bytes(),
        &h,
        &v.secret,
        Duration::from_secs(600),
        at(&v, 301),
    )
    .unwrap();
    webhook::verify_at(v.body.as_bytes(), &h, &v.secret, TOLERANCE, at(&v, 300)).unwrap();
}

#[test]
fn w4_signature_without_prefix_fails() {
    let v = vector();
    let bare = v.signature.trim_start_matches("sha256=");
    let e = rejected(
        &v,
        check(&v.body, &headers(bare, &v.timestamp), &v.secret, at(&v, 0)),
    );
    assert!(matches!(e, WebhookError::MalformedHeader(_)), "{e:?}");
}

#[test]
fn w5_secret_prefix_is_required() {
    let v = vector();
    let h = headers(&v.signature, &v.timestamp);
    for secret in [
        v.secret.replacen("octen_whsec_", "whsec_", 1),
        // The bare key would verify if the prefix were not required.
        v.secret["octen_whsec_".len()..].to_owned(),
    ] {
        let e = rejected(&v, check(&v.body, &h, &secret, at(&v, 0)));
        assert!(matches!(e, WebhookError::InvalidSecret), "{e:?}");
    }
}

#[test]
fn w6_malformed_secret_fails() {
    let v = vector();
    let h = headers(&v.signature, &v.timestamp);
    let key = &v.secret["octen_whsec_".len()..];
    for secret in [
        format!("octen_whsec_{}", "W".repeat(52)),
        format!("octen_whsec_{}", "0".repeat(51)),
        format!("octen_whsec_{}", key.to_lowercase()),
        format!("octen_whsec_{}é", &key[..51]),
    ] {
        let e = rejected(&v, check(&v.body, &h, &secret, at(&v, 0)));
        assert!(matches!(e, WebhookError::InvalidSecret), "{secret}: {e:?}");
    }
}

#[test]
fn w7_header_names_in_any_case_and_missing_headers() {
    let v = vector();
    let mut lower = HeaderMap::new();
    lower.insert("x-octen-signature", v.signature.parse().unwrap());
    lower.insert("x-octen-timestamp", v.timestamp.parse().unwrap());
    check(&v.body, &lower, &v.secret, at(&v, 0)).unwrap();
    for name in ["x-octen-signature", "x-octen-timestamp"] {
        let mut h = headers(&v.signature, &v.timestamp);
        h.remove(name);
        let e = rejected(&v, check(&v.body, &h, &v.secret, at(&v, 0)));
        assert!(
            matches!(e, WebhookError::MissingHeader(n) if n.eq_ignore_ascii_case(name)),
            "{e:?}"
        );
    }
}

#[test]
fn bad_timestamps_fail() {
    let v = vector();
    for ts in ["soon", "-1794873600", " 1794873600", &"9".repeat(13)] {
        let e = rejected(
            &v,
            check(&v.body, &headers(&v.signature, ts), &v.secret, at(&v, 0)),
        );
        assert!(matches!(e, WebhookError::MalformedHeader(_)), "{ts}: {e:?}");
    }
    // Non-ASCII digits are not a header value the HTTP types accept as text.
    let mut h = headers(&v.signature, &v.timestamp);
    h.insert(
        "x-octen-timestamp",
        reqwest::header::HeaderValue::from_bytes("١٧٩".as_bytes()).unwrap(),
    );
    rejected(&v, check(&v.body, &h, &v.secret, at(&v, 0)));
}

#[test]
fn malformed_signatures_fail() {
    let v = vector();
    let hex = v.signature.trim_start_matches("sha256=");
    for sig in [
        format!("sha256={}", hex.to_uppercase()),
        format!("sha256={}", &hex[..63]),
        "sha256=zz".into(),
    ] {
        let e = rejected(
            &v,
            check(&v.body, &headers(&sig, &v.timestamp), &v.secret, at(&v, 0)),
        );
        assert!(
            matches!(e, WebhookError::MalformedHeader(_)),
            "{sig}: {e:?}"
        );
    }
}

// A correctly signed delivery with a far-future timestamp is still outside the tolerance.
#[test]
fn far_future_timestamp_fails() {
    use hmac::{Hmac, Mac};
    let v = vector();
    let ts = "999999999999";
    let key = base32hex(&v.secret["octen_whsec_".len()..]);
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(&key).unwrap();
    mac.update(format!("{ts}.{}", v.body).as_bytes());
    let sig = format!("sha256={}", hex(&mac.finalize().into_bytes()));
    let e = rejected(&v, check(&v.body, &headers(&sig, ts), &v.secret, at(&v, 0)));
    assert!(matches!(e, WebhookError::TimestampOutOfTolerance), "{e:?}");
}

#[test]
fn default_clock_rejects_the_docs_vector_as_old() {
    let v = vector();
    let h = headers(&v.signature, &v.timestamp);
    let e = rejected(
        &v,
        webhook::verify(v.body.as_bytes(), &h, &v.secret, TOLERANCE),
    );
    assert!(matches!(e, WebhookError::TimestampOutOfTolerance), "{e:?}");
}

#[test]
fn payload_type_decodes_the_docs_body() {
    let v = vector();
    let p: octen::MonitorWebhookPayload = serde_json::from_str(&v.body).unwrap();
    assert!(p.monitor_id.is_some() && p.run_id.is_some());
    assert!(!p.items.unwrap().is_empty());
}

fn base32hex(s: &str) -> Vec<u8> {
    let mut bits = 0u64;
    let mut n = 0;
    let mut out = Vec::new();
    for c in s.bytes() {
        let v = match c {
            b'0'..=b'9' => c - b'0',
            _ => c - b'A' + 10,
        } as u64;
        bits = (bits << 5) | v;
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    out
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
