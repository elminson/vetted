//! State shared by the handlers, built once from the environment like the FastAPI app's
//! `app.core.config.Settings` and `app.core.db.engine`.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock},
    time::Duration,
};

use lettre::{
    AsyncSmtpTransport, Tokio1Executor,
    message::Mailbox,
    transport::smtp::{
        authentication::Credentials,
        client::{Tls, TlsParameters},
    },
};
use sqlx::{PgPool, postgres::PgPoolOptions};

/// `settings` from `app.core.config`: the values the ported handlers read.
pub struct Settings {
    pub secret_key: String,
    pub access_token_expire_minutes: i64,
    pub project_name: String,
    pub frontend_host: String,
    pub email_reset_token_expire_hours: i64,
    /// `EMAILS_FROM_NAME` (defaulting to `PROJECT_NAME`) and `EMAILS_FROM_EMAIL`.
    pub emails_from: Option<Mailbox>,
    /// The SMTP connection `send_email` opens, when `SMTP_HOST` is set.
    pub smtp: Option<AsyncSmtpTransport<Tokio1Executor>>,
}

impl Settings {
    /// `settings.emails_enabled`: `SMTP_HOST` and `EMAILS_FROM_EMAIL` are both set.
    pub fn emails_enabled(&self) -> bool {
        self.smtp.is_some() && self.emails_from.is_some()
    }
}

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub settings: Arc<Settings>,
}

impl AppState {
    /// Reads the same variables as `Settings()`. Like `create_engine`, the pool connects on first use.
    pub fn from_env() -> Self {
        let project_name = required("PROJECT_NAME");
        let emails_from = optional("EMAILS_FROM_EMAIL").map(|email| {
            let address = email.parse().expect("EMAILS_FROM_EMAIL must be an email address");
            let name = optional("EMAILS_FROM_NAME").unwrap_or_else(|| project_name.clone());
            Mailbox::new(Some(name), address)
        });
        let settings = Settings {
            secret_key: required("SECRET_KEY"),
            access_token_expire_minutes: integer("ACCESS_TOKEN_EXPIRE_MINUTES").unwrap_or(60 * 24 * 8),
            frontend_host: optional("FRONTEND_HOST")
                .unwrap_or_else(|| "http://localhost:5173".into()),
            email_reset_token_expire_hours: integer("EMAIL_RESET_TOKEN_EXPIRE_HOURS").unwrap_or(48),
            emails_from,
            smtp: optional("SMTP_HOST").map(|host| smtp_transport(&host)),
            project_name,
        };
        let db = PgPoolOptions::new()
            .connect_lazy(&sqlx_url(&required("DATABASE_URL")))
            .expect("DATABASE_URL must be a PostgreSQL URL");
        Self {
            db,
            settings: Arc::new(settings),
        }
    }
}

/// The client `emails` builds in `send_email`: STARTTLS when `SMTP_TLS` (the default), else
/// implicit TLS when `SMTP_SSL`, login when `SMTP_USER` is set, a 5 s socket timeout.
/// smtplib's default TLS context checks neither the certificate nor the host name.
fn smtp_transport(host: &str) -> AsyncSmtpTransport<Tokio1Executor> {
    let port = optional("SMTP_PORT")
        .map(|value| value.parse().expect("SMTP_PORT must be a port number"))
        .unwrap_or(587);
    let tls_parameters = || {
        TlsParameters::builder(host.to_owned())
            .dangerous_accept_invalid_certs(true)
            .dangerous_accept_invalid_hostnames(true)
            .build()
            .expect("SMTP TLS parameters")
    };
    let tls = if boolean("SMTP_TLS").unwrap_or(true) {
        Tls::Required(tls_parameters())
    } else if boolean("SMTP_SSL").unwrap_or(false) {
        Tls::Wrapper(tls_parameters())
    } else {
        Tls::None
    };
    let mut builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host)
        .port(port)
        .tls(tls)
        .timeout(Some(Duration::from_secs(5)));
    if let Some(user) = optional("SMTP_USER") {
        let password = optional("SMTP_PASSWORD").unwrap_or_default();
        builder = builder.credentials(Credentials::new(user, password));
    }
    builder.build()
}

/// A setting as pydantic-settings resolves it: the environment, then the dotenv file.
/// `env_ignore_empty=True`: an empty value counts as unset in both.
fn optional(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| DOTENV.get(name).filter(|value| !value.is_empty()).cloned())
}

/// The FastAPI app's `env_file="../.env"`, which it resolves from its backend directory: `ENV_FILE`
/// when set, else `../.env` from the working directory, else the FastAPI app's file beside this
/// crate (`cargo run` starts in the crate directory). A missing file is ignored, like pydantic-settings.
static DOTENV: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    let candidates = match std::env::var("ENV_FILE") {
        Ok(path) => vec![path],
        Err(_) => vec![
            "../.env".to_owned(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../template/.env").to_owned(),
        ],
    };
    candidates
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .map(|text| dotenv_values(&text))
        .unwrap_or_default()
});

/// `dotenv.dotenv_values`: `KEY=value` lines, `export ` prefix, `#` comments, quoted values,
/// and `${NAME}` / `${NAME:-default}` expanded from earlier lines, then the environment.
fn dotenv_values(text: &str) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for line in text.lines() {
        let line = line.trim_start();
        let line = line.strip_prefix("export ").unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, raw)) = line.split_once('=') else {
            continue;
        };
        let raw = raw.trim_start();
        let value = if let Some(quoted) = raw.strip_prefix('\'') {
            quoted.split('\'').next().unwrap_or_default().to_owned()
        } else if let Some(quoted) = raw.strip_prefix('"') {
            double_quoted(quoted)
        } else {
            let end = raw
                .char_indices()
                .find(|&(i, c)| c == '#' && raw[..i].ends_with([' ', '\t']))
                .map_or(raw.len(), |(i, _)| i);
            raw[..end].trim_end().to_owned()
        };
        let value = expand(&value, &values);
        values.insert(key.trim().to_owned(), value);
    }
    values
}

/// A double-quoted dotenv value up to its closing quote, with backslash escapes decoded.
fn double_quoted(text: &str) -> String {
    let mut value = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => value.push('\n'),
                Some('r') => value.push('\r'),
                Some('t') => value.push('\t'),
                Some(other @ ('"' | '\\' | '\'')) => value.push(other),
                Some(other) => {
                    value.push('\\');
                    value.push(other);
                }
                None => value.push('\\'),
            },
            c => value.push(c),
        }
    }
    value
}

/// POSIX-style `${NAME}` expansion; with `override=True` earlier file values win over the environment.
fn expand(value: &str, earlier: &HashMap<String, String>) -> String {
    let mut expanded = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        expanded.push_str(&rest[..start]);
        let inner = &rest[start + 2..start + end];
        let (name, default) = inner.split_once(":-").unwrap_or((inner, ""));
        let found = earlier
            .get(name)
            .cloned()
            .or_else(|| std::env::var(name).ok())
            .filter(|value| !value.is_empty());
        expanded.push_str(found.as_deref().unwrap_or(default));
        rest = &rest[start + end + 1..];
    }
    expanded.push_str(rest);
    expanded
}

fn required(name: &str) -> String {
    optional(name).unwrap_or_else(|| panic!("{name} must be set"))
}

fn integer(name: &str) -> Option<i64> {
    optional(name).map(|value| {
        value
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{name} must be an integer"))
    })
}

/// A `bool` field as pydantic reads it from a string.
fn boolean(name: &str) -> Option<bool> {
    optional(name).map(|value| match value.to_ascii_lowercase().as_str() {
        "1" | "on" | "t" | "true" | "y" | "yes" => true,
        "0" | "off" | "f" | "false" | "n" | "no" => false,
        _ => panic!("{name} must be a boolean"),
    })
}

/// SQLAlchemy names the driver in the scheme (`postgresql+psycopg://`); sqlx does not.
fn sqlx_url(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) if scheme.starts_with("postgres") => {
            let base = scheme.split('+').next().unwrap_or(scheme);
            format!("{base}://{rest}")
        }
        _ => url.to_owned(),
    }
}
