//! Email and token helpers from `app.utils`.

use std::time::{SystemTime, UNIX_EPOCH};

use lettre::{AsyncTransport, Message, message::header::ContentType};
use serde::Serialize;
use vetted::HttpError;

use crate::crud::internal_error;
use crate::state::Settings;

pub struct EmailData {
    pub html_content: String,
    pub subject: String,
}

/// `render_email_template`: Jinja2 with its defaults (no autoescape, undefined renders empty).
/// The templates only use `{{ name }}` substitutions.
fn render_email_template(template: &str, context: &[(&str, &str)]) -> String {
    let mut html = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(end) = rest[start..].find("}}") else {
            break;
        };
        html.push_str(&rest[..start]);
        let name = rest[start + 2..start + end].trim();
        if let Some((_, value)) = context.iter().find(|(key, _)| *key == name) {
            html.push_str(value);
        }
        rest = &rest[start + end + 2..];
    }
    html.push_str(rest);
    // Jinja2 drops a single trailing newline (`keep_trailing_newline=False`).
    if html.ends_with('\n') {
        html.pop();
    }
    html
}

pub fn generate_test_email(settings: &Settings, email_to: &str) -> EmailData {
    let subject = format!("{} - Test email", settings.project_name);
    let html_content = render_email_template(
        include_str!("../email-templates/test_email.html"),
        &[("project_name", &settings.project_name), ("email", email_to)],
    );
    EmailData {
        html_content,
        subject,
    }
}

pub fn generate_reset_password_email(
    settings: &Settings,
    email_to: &str,
    email: &str,
    token: &str,
) -> EmailData {
    let subject = format!("{} - Password recovery for user {email}", settings.project_name);
    let link = format!("{}/reset-password?token={token}", settings.frontend_host);
    let valid_hours = settings.email_reset_token_expire_hours.to_string();
    let html_content = render_email_template(
        include_str!("../email-templates/reset_password.html"),
        &[
            ("project_name", &settings.project_name),
            ("username", email),
            ("email", email_to),
            ("valid_hours", &valid_hours),
            ("link", &link),
        ],
    );
    EmailData {
        html_content,
        subject,
    }
}

pub fn generate_new_account_email(
    settings: &Settings,
    email_to: &str,
    username: &str,
    password: &str,
) -> EmailData {
    let subject = format!("{} - New account for user {username}", settings.project_name);
    let html_content = render_email_template(
        include_str!("../email-templates/new_account.html"),
        &[
            ("project_name", &settings.project_name),
            ("username", username),
            ("password", password),
            ("email", email_to),
            ("link", &settings.frontend_host),
        ],
    );
    EmailData {
        html_content,
        subject,
    }
}

/// The address pydantic's `EmailStr` stores: `email_validator`'s `normalized` form. Surrounding
/// spaces dropped, the local part NFC-normalized and lowercased when it is an RFC 2142 role name,
/// the domain mapped by IDNA UTS #46 (lowercased, `xn--` labels shown in Unicode).
pub fn normalize_email(email: &str) -> String {
    const CASE_INSENSITIVE_MAILBOX_NAMES: [&str; 15] = [
        "info", "marketing", "sales", "support", "abuse", "noc", "security", "postmaster",
        "hostmaster", "usenet", "news", "webmaster", "www", "uucp", "ftp",
    ];
    let email = email.trim();
    let Some((local, domain)) = email.rsplit_once('@') else {
        return email.to_owned();
    };
    let mut local: String = unicode_normalization::UnicodeNormalization::nfc(local).collect();
    if local.is_ascii() && CASE_INSENSITIVE_MAILBOX_NAMES.contains(&local.to_ascii_lowercase().as_str()) {
        local.make_ascii_lowercase();
    }
    let domain = if domain.starts_with('[') {
        domain.to_owned()
    } else {
        match idna::domain_to_unicode(domain) {
            (unicode, Ok(())) => unicode,
            (_, Err(_)) => domain.to_lowercase(),
        }
    };
    format!("{local}@{domain}")
}

/// `send_email`: fails (500) when email is not configured; like `emails` with
/// `fail_silently=True`, a refused or unreachable SMTP server is only logged.
pub async fn send_email(
    settings: &Settings,
    email_to: &str,
    subject: &str,
    html_content: &str,
) -> Result<(), HttpError> {
    let (Some(smtp), Some(from)) = (&settings.smtp, &settings.emails_from) else {
        // `assert settings.emails_enabled` (`SMTP_HOST` and `EMAILS_FROM_EMAIL` both set)
        return Err(internal_error());
    };
    let to = match email_to.parse() {
        Ok(to) => to,
        Err(err) => {
            eprintln!("send email result: invalid recipient {email_to:?}: {err}");
            return Ok(());
        }
    };
    let message = Message::builder()
        .from(from.clone())
        .to(to)
        .subject(subject)
        .header(ContentType::TEXT_HTML)
        .body(html_content.to_owned());
    match message {
        Ok(message) => match smtp.send(message).await {
            Ok(response) => eprintln!("send email result: {:?}", response.code()),
            Err(err) => eprintln!("send email result: {err}"),
        },
        Err(err) => eprintln!("send email result: {err}"),
    }
    Ok(())
}

/// `verify_password_reset_token`: the token's `sub`, or `None` when PyJWT rejects the token.
/// A valid token without `sub` raises `KeyError` in the FastAPI app, which answers 500.
pub fn verify_password_reset_token(settings: &Settings, token: &str) -> Result<Option<String>, HttpError> {
    match crate::security::decode_access_token(token, &settings.secret_key) {
        Ok(Some(sub)) => Ok(Some(sub)),
        Ok(None) => Err(internal_error()),
        Err(_) => Ok(None),
    }
}

/// `generate_password_reset_token`: an HS256 JWT `{"exp", "nbf", "sub"}` as PyJWT encodes it,
/// `exp` the float `expires.timestamp()` and `nbf` whole seconds.
pub fn generate_password_reset_token(settings: &Settings, email: &str) -> Result<String, HttpError> {
    #[derive(Serialize)]
    struct Claims<'a> {
        exp: f64,
        nbf: i64,
        sub: &'a str,
    }
    let now_micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros() as i64);
    let expires_micros = now_micros + settings.email_reset_token_expire_hours * 3600 * 1_000_000;
    let claims = Claims {
        exp: expires_micros as f64 / 1_000_000.0,
        nbf: now_micros.div_euclid(1_000_000),
        sub: email,
    };
    let key = jsonwebtoken::EncodingKey::from_secret(settings.secret_key.as_bytes())
        .map_err(|_| internal_error())?;
    jsonwebtoken::encode(
        &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
        &claims,
        &key,
    )
    .map_err(|_| internal_error())
}
