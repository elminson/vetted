//! Security schemes from the FastAPI app. Each answers like FastAPI's class does.
#![allow(dead_code)]

use axum::{
    extract::FromRequestParts,
    http::{
        HeaderValue, StatusCode,
        header::{AUTHORIZATION, WWW_AUTHENTICATE},
        request::Parts,
    },
    response::{IntoResponse, Response},
};
use std::{
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};

use argon2::{
    Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version,
    password_hash,
};
use regex::Regex;
use serde::Serialize;
use vetted::{HttpError, OperationInput};

/// The credential `OAuth2PasswordBearer` reads.
pub struct TokenCredential(pub String);

impl<S: Send + Sync> FromRequestParts<S> for TokenCredential {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let found = oauth2_token(parts);
        found
            .map(Self)
            .ok_or_else(|| rejection(401, "Not authenticated", Some("Bearer")))
    }
}

impl OperationInput for TokenCredential {}

/// FastAPI's `HTTPException` for a missing or malformed credential.
fn rejection(status: u16, detail: &str, challenge: Option<&'static str>) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::UNAUTHORIZED);
    let mut response = HttpError::new(status, detail).into_response();
    if let Some(challenge) = challenge {
        response
            .headers_mut()
            .insert(WWW_AUTHENTICATE, HeaderValue::from_static(challenge));
    }
    response
}

/// Splits `Authorization` like FastAPI's `get_authorization_scheme_param`.
fn scheme_param(parts: &Parts) -> Option<(&str, &str)> {
    let value = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, param) = value.split_once(' ').unwrap_or((value, ""));
    Some((scheme, param.trim()))
}

fn oauth2_token(parts: &Parts) -> Option<String> {
    let (scheme, param) = scheme_param(parts)?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| param.to_owned())
}

// `app.core.security`: tokens and password hashes.

/// `create_access_token`: an HS256 JWT with `exp` and `sub`, as PyJWT encodes it.
pub fn create_access_token(
    subject: &str,
    expires_minutes: i64,
    secret_key: &str,
) -> jsonwebtoken::errors::Result<String> {
    #[derive(Serialize)]
    struct Claims<'a> {
        exp: i64,
        sub: &'a str,
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    let claims = Claims {
        exp: now + expires_minutes * 60,
        sub: subject,
    };
    jsonwebtoken::encode(
        &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(secret_key.as_bytes())?,
    )
}

/// PyJWT raised `InvalidTokenError`: the signature, header or a registered claim is wrong.
#[derive(Debug)]
pub struct InvalidToken;

/// `jwt.decode(token, secret_key, algorithms=["HS256"])` with PyJWT's default options,
/// then `TokenPayload(**payload)`: the token's `sub`, if it has one.
pub fn decode_access_token(token: &str, secret_key: &str) -> Result<Option<String>, InvalidToken> {
    use serde_json::Value;

    // `_load`: the last `.` ends the signing input, the first `.` ends the header.
    let (signing_input, crypto_segment) = token.rsplit_once('.').ok_or(InvalidToken)?;
    let (header_segment, payload_segment) = signing_input.split_once('.').ok_or(InvalidToken)?;
    let header: serde_json::Map<String, Value> =
        serde_json::from_slice(&base64url_segment(header_segment)?).map_err(|_| InvalidToken)?;
    // A detached payload (`"b64": false`) needs an argument the app never passes.
    if header.get("b64") == Some(&Value::Bool(false)) {
        return Err(InvalidToken);
    }
    let payload = base64url_segment(payload_segment)?;
    base64url_segment(crypto_segment)?;

    // `_validate_headers`
    if header.get("kid").is_some_and(|kid| !kid.is_string()) {
        return Err(InvalidToken);
    }
    if let Some(crit) = header.get("crit") {
        let crit = crit.as_array().filter(|crit| !crit.is_empty()).ok_or(InvalidToken)?;
        for ext in crit {
            let ext = ext.as_str().ok_or(InvalidToken)?;
            if ext != "b64" || !header.contains_key(ext) {
                return Err(InvalidToken);
            }
        }
    }

    // `_verify_signature`
    if header.get("alg").and_then(Value::as_str) != Some("HS256") {
        return Err(InvalidToken);
    }
    // Only an empty secret is refused, and `AppState::from_env` requires a non-empty one.
    let key =
        jsonwebtoken::DecodingKey::from_secret(secret_key.as_bytes()).map_err(|_| InvalidToken)?;
    // The segment decoded above, so jsonwebtoken (which takes no padding) decodes it the same.
    let verified = jsonwebtoken::crypto::verify(
        crypto_segment.trim_end_matches('='),
        signing_input.as_bytes(),
        &key,
        jsonwebtoken::Algorithm::HS256,
    )
    .map_err(|_| InvalidToken)?;
    if !verified {
        return Err(InvalidToken);
    }

    // `_decode_payload` and `_validate_claims`, with no leeway, audience or issuer.
    let payload: serde_json::Map<String, Value> =
        serde_json::from_slice(&payload).map_err(|_| InvalidToken)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64());
    if let Some(iat) = payload.get("iat") {
        if python_int(iat)? > now {
            return Err(InvalidToken);
        }
    }
    if let Some(nbf) = payload.get("nbf") {
        if python_int(nbf)? > now {
            return Err(InvalidToken);
        }
    }
    if let Some(exp) = payload.get("exp") {
        if python_int(exp)? <= now {
            return Err(InvalidToken);
        }
    }
    if payload.get("aud").is_some_and(python_truthy) {
        return Err(InvalidToken);
    }
    if payload.get("jti").is_some_and(|jti| !jti.is_string()) {
        return Err(InvalidToken);
    }
    match payload.get("sub") {
        None => Ok(None),
        Some(Value::String(sub)) => Ok(Some(sub.clone())),
        Some(_) => Err(InvalidToken),
    }
}

/// PyJWT's `_decode_base64url_segment`: base64url with at most two `=`, only when the
/// segment is a whole number of quanta, and no stray bits (it must re-encode to itself).
fn base64url_segment(segment: &str) -> Result<Vec<u8>, InvalidToken> {
    use base64::Engine;

    let stripped = segment.trim_end_matches('=');
    let padding = segment.len() - stripped.len();
    if padding > 2 || (padding > 0 && segment.len() % 4 != 0) {
        return Err(InvalidToken);
    }
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(stripped)
        .map_err(|_| InvalidToken)
}

/// Python's `int(value)` for a JSON value, as a float to compare with `time()`.
fn python_int(value: &serde_json::Value) -> Result<f64, InvalidToken> {
    use serde_json::Value;

    match value {
        Value::Bool(flag) => Ok(f64::from(u8::from(*flag))),
        Value::Number(number) => match (number.as_i64(), number.as_u64(), number.as_f64()) {
            (Some(int), _, _) => Ok(int as f64),
            (_, Some(int), _) => Ok(int as f64),
            (_, _, Some(float)) if float.is_finite() => Ok(float.trunc()),
            _ => Err(InvalidToken),
        },
        // `int(" -1_000 ")`: surrounding whitespace, a sign, digits with single `_` between.
        Value::String(text) => {
            let text = text.trim();
            let (negative, digits) = match text.as_bytes().first() {
                Some(b'-') => (true, &text[1..]),
                Some(b'+') => (false, &text[1..]),
                _ => (false, text),
            };
            let well_formed = !digits.is_empty()
                && digits.split('_').all(|group| {
                    !group.is_empty() && group.bytes().all(|byte| byte.is_ascii_digit())
                });
            if !well_formed {
                return Err(InvalidToken);
            }
            let magnitude: f64 = digits.replace('_', "").parse().map_err(|_| InvalidToken)?;
            Ok(if negative { -magnitude } else { magnitude })
        }
        Value::Null | Value::Array(_) | Value::Object(_) => Err(InvalidToken),
    }
}

/// Python truthiness of a JSON value.
fn python_truthy(value: &serde_json::Value) -> bool {
    use serde_json::Value;

    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
    }
}

/// pwdlib raises (and FastAPI answers 500) for a hash it cannot read or verify.
#[derive(Debug)]
pub struct HashError;

/// argon2-cffi's defaults, which pwdlib's `Argon2Hasher()` hashes with.
const ARGON2_M_COST: u32 = 65536;
const ARGON2_T_COST: u32 = 3;
const ARGON2_P_COST: u32 = 4;
const ARGON2_HASH_LEN: usize = 32;
const ARGON2_SALT_LEN: usize = 16;

static ARGON2_HASH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\$argon2(id|i|d)\$(?:v=\d+\$)?m=\d+,t=\d+,p=\d+(?:\$[^$]+(?:\$.+?)?)?$",
    )
    .expect("argon2 hash pattern")
});
static BCRYPT_HASH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\$2[abxy]\$\d{2}\$[A-Za-z0-9+/.]{22}[A-Za-z0-9+/.]{31}$")
        .expect("bcrypt hash pattern")
});

fn argon2_hasher() -> Argon2<'static> {
    let params = Params::new(
        ARGON2_M_COST,
        ARGON2_T_COST,
        ARGON2_P_COST,
        Some(ARGON2_HASH_LEN),
    )
    .expect("argon2 parameters");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// `get_password_hash`: Argon2id with argon2-cffi's default parameters.
pub fn get_password_hash(password: &str) -> Result<String, HashError> {
    // Draws a 16-byte salt, argon2-cffi's default length.
    argon2_hasher()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|_| HashError)
}

/// `verify_password` (pwdlib's `verify_and_update` with Argon2 first, then bcrypt):
/// whether `password` matches, and a new hash when the stored one should be replaced.
pub fn verify_password(
    password: &str,
    hashed_password: &str,
) -> Result<(bool, Option<String>), HashError> {
    let needs_rehash = if ARGON2_HASH.is_match(hashed_password) {
        let parsed = PasswordHash::new(hashed_password).map_err(|_| HashError)?;
        match argon2_hasher().verify_password(password.as_bytes(), &parsed) {
            Ok(()) => argon2_needs_rehash(&parsed)?,
            Err(password_hash::Error::PasswordInvalid) => return Ok((false, None)),
            Err(_) => return Err(HashError),
        }
    } else if BCRYPT_HASH.is_match(hashed_password) {
        // bcrypt 5 refuses passwords over 72 bytes instead of truncating them.
        if !bcrypt::non_truncating_verify(password, hashed_password).map_err(|_| HashError)? {
            return Ok((false, None));
        }
        // bcrypt is not the current hasher, so a match is always rehashed with Argon2.
        true
    } else {
        return Err(HashError);
    };
    let updated = needs_rehash
        .then(|| get_password_hash(password))
        .transpose()?;
    Ok((true, updated))
}

/// argon2-cffi's `check_needs_rehash`: the hash was not made with the current parameters.
fn argon2_needs_rehash(hash: &PasswordHash) -> Result<bool, HashError> {
    let params = Params::try_from(hash).map_err(|_| HashError)?;
    let current = hash.algorithm.as_str() == "argon2id"
        && hash.version == Some(Version::V0x13 as u32)
        && params.m_cost() == ARGON2_M_COST
        && params.t_cost() == ARGON2_T_COST
        && params.p_cost() == ARGON2_P_COST
        && hash.hash.as_ref().map(|output| output.len()) == Some(ARGON2_HASH_LEN)
        && hash.salt.as_ref().map(|salt| salt.len()) == Some(ARGON2_SALT_LEN);
    Ok(!current)
}
