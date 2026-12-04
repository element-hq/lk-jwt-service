// Copyright 2026 Element Creations Ltd.
//
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Element-Commercial
// Please see LICENSE files in the repository root for full details.

//! Environment-driven configuration parsing.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use rust_yaml::{Value, Yaml};
use secrecy::{ExposeSecret, SecretString};
use tracing::{info, warn};

use crate::helper::CsApiUrl;

/// A Redis connection URL.
#[derive(Clone, PartialEq)]
pub struct RedisUrl(url::Url);

impl RedisUrl {
    /// Produces the full URL, including the password if there is one.
    pub fn expose(&self) -> &str {
        self.0.as_str()
    }
}

impl std::str::FromStr for RedisUrl {
    type Err = url::ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        url::Url::parse(s).map(Self)
    }
}

impl std::fmt::Display for RedisUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut redacted = self.0.clone();
        // Strip the password from the URL if needed.
        if redacted.password().is_some() {
            // Only fails for URLs that cannot carry credentials, which
            // therefore cannot have had a password to begin with.
            let _ = redacted.set_password(Some("REDACTED"));
        }
        write!(f, "{redacted}")
    }
}

impl std::fmt::Debug for RedisUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Reuse the `Display` implementation to strip the password from
        // the URL if needed.
        write!(f, "{:?}", self.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub key: String,
    pub secret: SecretString,
    pub lk_url: String,
    pub skip_verify_tls: bool,
    pub lk_jwt_bind: String,
    /// The period at which the job worker re-checks whether connected
    /// participants are still present on the SFU. Zero (the default) disables
    /// the sanity check entirely.
    /// Configure via LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS (unit: seconds).
    pub sanity_check_interval: Duration,
    /// Map of URLs for the Client-Server API keyed by server name. These will
    /// be preferred over .well-known resolution for the contained server names.
    pub cs_api_url_overrides: HashMap<String, CsApiUrl>,
    /// Connection URL for the Redis store.
    pub redis_url: Option<RedisUrl>,
    /// Tokens used for authenticating requests to and from the homeserver.
    pub app_service_config: AppServiceConfig,
    /// Whether issued tokens grant participants the right to update their own
    /// metadata.
    pub can_update_own_metadata: bool,
}

/// Configuration options used for running as an application service.
#[derive(Debug, Clone, Default)]
pub struct AppServiceConfig {
    /// A secret token that will be used to authenticate requests to the homeserver.
    pub as_token: SecretString,
    /// A secret token that the homeserver will use to authenticate requests to this service.
    pub hs_token: SecretString,
    /// The associated homeserver's server_name.
    pub hs_server_name: String,
    /// The homeservers whose users may publish on the SFU when their token
    /// request is relayed over federation.
    pub remote_can_publish_homeservers: Vec<String>,
}

#[cfg(test)]
impl PartialEq for Config {
    fn eq(&self, other: &Self) -> bool {
        // The exhaustive destructuring lets us notice when adding
        // a field requires an update of this implementation.
        let Self {
            key,
            secret,
            lk_url,
            skip_verify_tls,
            lk_jwt_bind,
            sanity_check_interval,
            cs_api_url_overrides,
            redis_url,
            app_service_config,
            can_update_own_metadata,
        } = self;
        *key == other.key
            && secret.expose_secret() == other.secret.expose_secret()
            && *lk_url == other.lk_url
            && *skip_verify_tls == other.skip_verify_tls
            && *lk_jwt_bind == other.lk_jwt_bind
            && *sanity_check_interval == other.sanity_check_interval
            && *cs_api_url_overrides == other.cs_api_url_overrides
            && *redis_url == other.redis_url
            && *app_service_config == other.app_service_config
            && *can_update_own_metadata == other.can_update_own_metadata
    }
}

#[cfg(test)]
impl PartialEq for AppServiceConfig {
    fn eq(&self, other: &Self) -> bool {
        // The exhaustive destructuring lets us notice when adding
        // a field requires an update of this implementation.
        let Self {
            as_token,
            hs_token,
            hs_server_name,
            remote_can_publish_homeservers,
        } = self;
        as_token.expose_secret() == other.as_token.expose_secret()
            && hs_token.expose_secret() == other.hs_token.expose_secret()
            && *hs_server_name == other.hs_server_name
            && *remote_can_publish_homeservers == other.remote_can_publish_homeservers
    }
}

fn env_var(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// Parses a comma- or whitespace-separated list of server names.
fn parse_server_list(raw: &str) -> Vec<String> {
    raw.replace(',', " ")
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

pub fn read_key_secret() -> Result<(String, SecretString), String> {
    let mut key = env_var("LIVEKIT_KEY");
    let mut secret = env_var("LIVEKIT_SECRET");
    let key_path = env_var("LIVEKIT_KEY_FROM_FILE");
    let secret_path = env_var("LIVEKIT_SECRET_FROM_FILE");
    let key_secret_path = env_var("LIVEKIT_KEY_FILE");

    if !key_secret_path.is_empty() {
        let key_secret = std::fs::read_to_string(&key_secret_path).map_err(|e| e.to_string())?;
        let parts: Vec<&str> = key_secret.split(':').collect();
        if parts.len() != 2 {
            return Err("invalid key secret file format!".into());
        }
        info!(
            key_secret_path,
            "Using LiveKit API key and secret from LIVEKIT_KEY_FILE"
        );
        key = parts[0].to_owned();
        secret = parts[1].to_owned();
    } else {
        if !key_path.is_empty() {
            key = std::fs::read_to_string(&key_path).map_err(|e| e.to_string())?;
            info!(key_path, "Using LiveKit API key from LIVEKIT_KEY_FROM_FILE");
        } else {
            info!("Using LiveKit API key from LIVEKIT_KEY");
        }
        if !secret_path.is_empty() {
            secret = std::fs::read_to_string(&secret_path).map_err(|e| e.to_string())?;
            info!(
                secret_path,
                "Using LiveKit API secret from LIVEKIT_SECRET_FROM_FILE"
            );
        } else {
            info!("Using LiveKit API secret from LIVEKIT_SECRET");
        }
    }

    let trim_chars: &[char] = &[' ', '\r', '\n'];
    Ok((
        key.trim_matches(trim_chars).to_owned(),
        secret.trim_matches(trim_chars).to_owned().into(),
    ))
}

/// The error reported when the application service configuration is incomplete.
const APP_SERVICE_CONFIG_MISSING_MSG: &str = "The app service token(s) (LIVEKIT_AS_TOKEN/LIVEKIT_HS_TOKEN or \
     LIVEKIT_AS_REGISTRATION_FILE) and LIVEKIT_HS_SERVER_NAME must be set.";

/// Read the application service configuration from environment variables.
pub fn read_app_service_config() -> Result<AppServiceConfig, String> {
    let hs_server_name = env_var("LIVEKIT_HS_SERVER_NAME").trim().to_owned();
    let path = env_var("LIVEKIT_AS_REGISTRATION_FILE");

    // Unset means the default of letting no remote user publish.
    let remote_can_publish_homeservers = std::env::var("LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS")
        .map(|raw| parse_server_list(&raw))
        .unwrap_or_default();

    let config = if !path.is_empty() {
        let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let yaml = Yaml::new();
        // Only report the location of the problem. The parser's own error message quotes
        // the offending and surrounding lines of the file, which may contain secrets.
        let parsed = yaml.load_str(&content).map_err(|e| match e.position() {
            Some(position) => format!(
                "Could not parse app service registration file: invalid YAML at line {}, column {}",
                position.line, position.column
            ),
            None => "Could not parse app service registration file: invalid YAML".to_owned(),
        })?;
        if parsed.as_mapping().is_none() {
            return Err(
                "Could not parse app service registration file: invalid root element".into(),
            );
        }
        let as_token = read_app_service_registration_secret(&parsed, "as_token")?;
        let hs_token = read_app_service_registration_secret(&parsed, "hs_token")?;
        info!(
            path,
            "Using application service configuration from LIVEKIT_AS_REGISTRATION_FILE"
        );
        AppServiceConfig {
            as_token,
            hs_token,
            hs_server_name,
            remote_can_publish_homeservers,
        }
    } else {
        let as_token = env_var("LIVEKIT_AS_TOKEN").trim().to_owned().into();
        let hs_token = env_var("LIVEKIT_HS_TOKEN").trim().to_owned().into();
        info!("Using application service configuration from LIVEKIT_AS_TOKEN and LIVEKIT_HS_TOKEN");
        AppServiceConfig {
            as_token,
            hs_token,
            hs_server_name,
            remote_can_publish_homeservers,
        }
    };

    if config.as_token.expose_secret().is_empty()
        || config.hs_token.expose_secret().is_empty()
        || config.hs_server_name.is_empty()
    {
        return Err(APP_SERVICE_CONFIG_MISSING_MSG.into());
    }

    Ok(config)
}

/// Reads a required, trimmed string field from a parsed app service
/// registration file and wraps it in a `SecretString`.
fn read_app_service_registration_secret(
    parsed: &Value,
    field: &str,
) -> Result<SecretString, String> {
    Ok(parsed
        .get_str(field)
        .ok_or_else(|| {
            format!("Could not parse app service registration file: no {field} property")
        })?
        .as_str()
        .ok_or_else(|| {
            format!(
                "Could not parse app service registration file: invalid value for {field} property"
            )
        })?
        .trim()
        .to_owned()
        .into())
}

pub fn read_cs_api_url_overrides(raw: &str) -> Result<HashMap<String, CsApiUrl>, String> {
    let mut m = HashMap::new();
    if !raw.is_empty() {
        for entry in raw.split(',') {
            let Some((server, url)) = entry.split_once('=') else {
                return Err(format!("invalid entry {entry:?}, expected server_name=url"));
            };
            let server = server.trim();
            let url = url.trim();
            if server.is_empty() || url.is_empty() {
                return Err(format!("invalid entry {entry:?}, expected server_name=url"));
            }
            m.insert(server.to_owned(), CsApiUrl(url.to_owned()));
        }
    }
    Ok(m)
}

pub fn parse_bind() -> Result<String, String> {
    let mut lk_jwt_bind = env_var("LIVEKIT_JWT_BIND");
    let mut lk_jwt_port = env_var("LIVEKIT_JWT_PORT");

    if lk_jwt_bind.is_empty() {
        if lk_jwt_port.is_empty() {
            lk_jwt_port = "8080".into();
        } else {
            warn!("!!! LIVEKIT_JWT_PORT is deprecated, use LIVEKIT_JWT_BIND !!!");
        }
        lk_jwt_bind = format!(":{lk_jwt_port}");
    } else if !lk_jwt_port.is_empty() {
        return Err("LIVEKIT_JWT_BIND and LIVEKIT_JWT_PORT must not be set together".into());
    }

    Ok(lk_jwt_bind)
}

pub fn parse_config() -> Result<Config, String> {
    let skip_verify_tls =
        env_var("LIVEKIT_INSECURE_SKIP_VERIFY_TLS") == "YES_I_KNOW_WHAT_I_AM_DOING";
    if skip_verify_tls {
        warn!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
        warn!("!!! WARNING !!!  LIVEKIT_INSECURE_SKIP_VERIFY_TLS        !!! WARNING !!!");
        warn!("!!! WARNING !!!  Allow to skip invalid TLS certificates  !!! WARNING !!!");
        warn!("!!! WARNING !!!  Use only for testing or debugging       !!! WARNING !!!");
        warn!("!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!");
    }

    let (key, secret) = read_key_secret()?;
    let lk_url = env_var("LIVEKIT_URL");

    if key.is_empty() || secret.expose_secret().is_empty() || lk_url.is_empty() {
        return Err("LIVEKIT_KEY* / LIVEKIT_SECRET* and LIVEKIT_URL must be set".into());
    }

    if std::env::var_os("LIVEKIT_FULL_ACCESS_HOMESERVERS").is_some() {
        warn!("LIVEKIT_FULL_ACCESS_HOMESERVERS is no longer supported and ignored");
    }

    let lk_jwt_bind = parse_bind()?;

    let can_update_own_metadata = env_var("LIVEKIT_CAN_UPDATE_OWN_METADATA")
        .trim()
        .eq_ignore_ascii_case("true");

    let mut sanity_check_interval = Duration::ZERO;
    let sanity_check_raw = env_var("LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS");
    if !sanity_check_raw.is_empty() {
        match sanity_check_raw.parse::<i64>() {
            Ok(secs) if secs >= 0 => {
                sanity_check_interval = Duration::from_secs(secs as u64);
            }
            _ => {
                return Err(format!(
                    "LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS must be a non-negative integer, got {sanity_check_raw:?}"
                ));
            }
        }
    }

    let cs_api_url_overrides = read_cs_api_url_overrides(&env_var("LIVEKIT_CS_API_URL_OVERRIDES"))
        .map_err(|e| format!("failed parsing LIVEKIT_CS_API_URL_OVERRIDES: {e}"))?;

    let app_service_config = read_app_service_config()?;

    let redis_url_string = env_var("LIVEKIT_REDIS_URL");
    let redis_password = env_var("LIVEKIT_REDIS_PASSWORD");
    let redis_url = if redis_url_string.is_empty() {
        if !redis_password.is_empty() {
            warn!(
                "LIVEKIT_REDIS_PASSWORD was set without setting LIVEKIT_REDIS_URL. Continuing without Redis support"
            );
        }
        None
    } else {
        let mut parsed_url = url::Url::parse(&redis_url_string)
            .map_err(|err| format!("Could not parse LIVEKIT_REDIS_URL: {err}"))?;
        if !redis_password.is_empty() && parsed_url.set_password(Some(&redis_password)).is_err() {
            return Err(
                "LIVEKIT_REDIS_PASSWORD was set but couldn't be combined with LIVEKIT_REDIS_URL"
                    .into(),
            );
        }
        Some(RedisUrl(parsed_url))
    };

    Ok(Config {
        key,
        secret,
        lk_url,
        skip_verify_tls,
        lk_jwt_bind,
        sanity_check_interval,
        cs_api_url_overrides,
        redis_url,
        app_service_config,
        can_update_own_metadata,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum BindAddresses {
    Tcp(Vec<String>),
    Unix(PathBuf),
}

/// Expands a bind address into the socket addresses to try, in order. A bare
/// ":port" means "all interfaces": the IPv6 wildcard is tried first (dual
/// stack on most systems) with the IPv4 wildcard as fallback. A value starting
/// with "/" is the path of a unix socket.
pub fn bind_addresses(lk_jwt_bind: &str) -> BindAddresses {
    if lk_jwt_bind.starts_with('/') {
        return BindAddresses::Unix(PathBuf::from(lk_jwt_bind));
    }
    match lk_jwt_bind.strip_prefix(':') {
        Some(port) => BindAddresses::Tcp(vec![format!("[::]:{port}"), format!("0.0.0.0:{port}")]),
        None => BindAddresses::Tcp(vec![lk_jwt_bind.to_owned()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_key_secret() {
        struct Case {
            name: &'static str,
            env: Vec<(&'static str, &'static str)>,
            expected_key: &'static str,
            expected_secret: &'static str,
        }
        let cases = [
            Case {
                name: "Read from env",
                env: vec![
                    ("LIVEKIT_KEY", "from_env_pheethiewixohp9eecheeGhuayeeph4l"),
                    (
                        "LIVEKIT_SECRET",
                        "from_env_ahb8eiwae0viey7gee4ieNgahgeeQuie",
                    ),
                ],
                expected_key: "from_env_pheethiewixohp9eecheeGhuayeeph4l",
                expected_secret: "from_env_ahb8eiwae0viey7gee4ieNgahgeeQuie",
            },
            Case {
                name: "Read from livekit keysecret",
                env: vec![("LIVEKIT_KEY_FILE", "./tests/keysecret.yaml")],
                expected_key: "keysecret_iethuB2LeLiNuishiaKeephei9jaatio",
                expected_secret: "keysecret_xefaingo4oos6ohla9phiMieBu3ohJi2",
            },
            Case {
                name: "Read from file",
                env: vec![
                    ("LIVEKIT_KEY_FROM_FILE", "./tests/key"),
                    ("LIVEKIT_SECRET_FROM_FILE", "./tests/secret"),
                ],
                expected_key: "from_file_oquusheiheiw4Iegah8te3Vienguus5a",
                expected_secret: "from_file_vohmahH3eeyieghohSh3kee8feuPhaim",
            },
            Case {
                name: "Read from file key only",
                env: vec![
                    ("LIVEKIT_KEY_FROM_FILE", "./tests/key"),
                    (
                        "LIVEKIT_SECRET",
                        "from_env_ahb8eiwae0viey7gee4ieNgahgeeQuie",
                    ),
                ],
                expected_key: "from_file_oquusheiheiw4Iegah8te3Vienguus5a",
                expected_secret: "from_env_ahb8eiwae0viey7gee4ieNgahgeeQuie",
            },
            Case {
                name: "Read from file secret only",
                env: vec![
                    ("LIVEKIT_SECRET_FROM_FILE", "./tests/secret"),
                    ("LIVEKIT_KEY", "from_env_qui8aiTopiekiechah9oocbeimeew2O"),
                ],
                expected_key: "from_env_qui8aiTopiekiechah9oocbeimeew2O",
                expected_secret: "from_file_vohmahH3eeyieghohSh3kee8feuPhaim",
            },
            Case {
                name: "Empty if secret no env",
                env: vec![],
                expected_key: "",
                expected_secret: "",
            },
        ];

        for tc in cases {
            let vars: Vec<(&str, Option<&str>)> =
                tc.env.iter().map(|(k, v)| (*k, Some(*v))).collect();
            temp_env::with_vars(vars, || {
                let (key, secret) = read_key_secret().expect("read_key_secret failed");
                assert_eq!(
                    (key.as_str(), secret.expose_secret()),
                    (tc.expected_key, tc.expected_secret),
                    "{}: expected key/secret to be {:?}/{:?} but got {:?}/{:?}",
                    tc.name,
                    tc.expected_key,
                    tc.expected_secret,
                    key,
                    secret.expose_secret(),
                );
            });
        }
    }

    #[test]
    fn test_read_app_service_config() {
        struct Case {
            name: &'static str,
            registration_file_content: Option<&'static str>,
            extra_env: Vec<(&'static str, &'static str)>,
            expected: Option<AppServiceConfig>,
        }
        let cases = [
            Case {
                name: "No env is rejected",
                registration_file_content: None,
                extra_env: vec![],
                expected: None,
            },
            Case {
                name: "Read from env",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                ],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_env_pheethiewixohp9eecheeGh".into(),
                    hs_token: "hs_token_env_ahb8eiwae0viey7gee4ieNg".into(),
                    hs_server_name: "example.com".to_owned(),
                    ..Default::default()
                }),
            },
            Case {
                name: "Server name is trimmed",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", " example.com \n"),
                ],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_env_pheethiewixohp9eecheeGh".into(),
                    hs_token: "hs_token_env_ahb8eiwae0viey7gee4ieNg".into(),
                    hs_server_name: "example.com".to_owned(),
                    ..Default::default()
                }),
            },
            Case {
                name: "Blank server name is rejected",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "  "),
                ],
                expected: None,
            },
            Case {
                name: "Read from registration file",
                registration_file_content: Some(
                    "as_token: as_token_yaml_iethuB2LeLiNuishiaKe\nhs_token: hs_token_yaml_xefaingo4oos6ohla9ph\n",
                ),
                extra_env: vec![("LIVEKIT_HS_SERVER_NAME", "example.com")],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_yaml_iethuB2LeLiNuishiaKe".into(),
                    hs_token: "hs_token_yaml_xefaingo4oos6ohla9ph".into(),
                    hs_server_name: "example.com".to_owned(),
                    ..Default::default()
                }),
            },
            Case {
                name: "Registration file takes precedence over env vars",
                registration_file_content: Some(
                    "as_token: as_token_yaml_iethuB2LeLiNuishiaKe\nhs_token: hs_token_yaml_xefaingo4oos6ohla9ph\n",
                ),
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_ignored"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ignored"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                ],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_yaml_iethuB2LeLiNuishiaKe".into(),
                    hs_token: "hs_token_yaml_xefaingo4oos6ohla9ph".into(),
                    hs_server_name: "example.com".to_owned(),
                    ..Default::default()
                }),
            },
            Case {
                name: "Remote publishing defaults to nobody",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                ],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_env_pheethiewixohp9eecheeGh".into(),
                    hs_token: "hs_token_env_ahb8eiwae0viey7gee4ieNg".into(),
                    hs_server_name: "example.com".to_owned(),
                    remote_can_publish_homeservers: vec![],
                }),
            },
            Case {
                name: "Remote publishing allowed for everyone by a wildcard",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS", "*"),
                ],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_env_pheethiewixohp9eecheeGh".into(),
                    hs_token: "hs_token_env_ahb8eiwae0viey7gee4ieNg".into(),
                    hs_server_name: "example.com".to_owned(),
                    remote_can_publish_homeservers: vec!["*".to_owned()],
                }),
            },
            Case {
                name: "Remote publishing restricted to listed homeservers",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    (
                        "LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS",
                        "bob.com, carol.com",
                    ),
                ],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_env_pheethiewixohp9eecheeGh".into(),
                    hs_token: "hs_token_env_ahb8eiwae0viey7gee4ieNg".into(),
                    hs_server_name: "example.com".to_owned(),
                    remote_can_publish_homeservers: vec![
                        "bob.com".to_owned(),
                        "carol.com".to_owned(),
                    ],
                }),
            },
            Case {
                name: "Remote publishing disabled by an empty list",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_REMOTE_CAN_PUBLISH_HOMESERVERS", ""),
                ],
                expected: Some(AppServiceConfig {
                    as_token: "as_token_env_pheethiewixohp9eecheeGh".into(),
                    hs_token: "hs_token_env_ahb8eiwae0viey7gee4ieNg".into(),
                    hs_server_name: "example.com".to_owned(),
                    remote_can_publish_homeservers: vec![],
                }),
            },
            Case {
                name: "Registration file tokens without hs_server_name is rejected",
                registration_file_content: Some(
                    "as_token: as_token_yaml_iethuB2LeLiNuishiaKe\nhs_token: hs_token_yaml_xefaingo4oos6ohla9ph\n",
                ),
                extra_env: vec![],
                expected: None,
            },
            Case {
                name: "Only LIVEKIT_AS_TOKEN set is rejected",
                registration_file_content: None,
                extra_env: vec![("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh")],
                expected: None,
            },
            Case {
                name: "Only LIVEKIT_HS_TOKEN set is rejected",
                registration_file_content: None,
                extra_env: vec![("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg")],
                expected: None,
            },
            Case {
                name: "Only LIVEKIT_HS_SERVER_NAME set is rejected",
                registration_file_content: None,
                extra_env: vec![("LIVEKIT_HS_SERVER_NAME", "example.com")],
                expected: None,
            },
            Case {
                name: "AS/HS tokens without LIVEKIT_HS_SERVER_NAME is rejected",
                registration_file_content: None,
                extra_env: vec![
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                ],
                expected: None,
            },
            Case {
                name: "Registration file does not exist",
                registration_file_content: None,
                extra_env: vec![(
                    "LIVEKIT_AS_REGISTRATION_FILE",
                    "./tests/does_not_exist_as_app-service.yaml",
                )],
                expected: None,
            },
            Case {
                name: "Registration file invalid yaml",
                registration_file_content: Some("as_token: [unterminated\n"),
                extra_env: vec![],
                expected: None,
            },
            Case {
                name: "Registration file root not a mapping",
                registration_file_content: Some("- as_token\n- hs_token\n"),
                extra_env: vec![],
                expected: None,
            },
            Case {
                name: "Registration file missing as_token",
                registration_file_content: Some("hs_token: hs_token_value\n"),
                extra_env: vec![],
                expected: None,
            },
            Case {
                name: "Registration file missing hs_token",
                registration_file_content: Some("as_token: as_token_value\n"),
                extra_env: vec![],
                expected: None,
            },
            Case {
                name: "Registration file as_token wrong type",
                registration_file_content: Some("as_token: [1, 2, 3]\nhs_token: hs_token_value\n"),
                extra_env: vec![],
                expected: None,
            },
            Case {
                name: "Registration file hs_token wrong type",
                registration_file_content: Some("as_token: as_token_value\nhs_token: [1, 2, 3]\n"),
                extra_env: vec![],
                expected: None,
            },
        ];

        for (i, tc) in cases.iter().enumerate() {
            let temp_path = tc.registration_file_content.map(|content| {
                let path = std::env::temp_dir()
                    .join(format!("lk_jwt_service_test_as_registration_{i}.yaml"));
                std::fs::write(&path, content).expect("failed to write temp registration file");
                path
            });
            let temp_path_str = temp_path.as_ref().map(|p| p.to_str().unwrap().to_owned());

            let mut vars: Vec<(&str, Option<&str>)> =
                tc.extra_env.iter().map(|(k, v)| (*k, Some(*v))).collect();
            if let Some(path_str) = &temp_path_str {
                vars.push(("LIVEKIT_AS_REGISTRATION_FILE", Some(path_str.as_str())));
            }

            temp_env::with_vars(vars, || {
                let got = read_app_service_config();
                if let Some(expected) = &tc.expected {
                    assert_eq!(
                        got.as_ref(),
                        Ok(expected),
                        "{}: as_tokens mismatch",
                        tc.name
                    );
                } else {
                    assert!(got.is_err());
                }
            });

            if let Some(path) = temp_path {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    #[test]
    fn test_read_cs_api_url_overrides() {
        struct Case {
            name: &'static str,
            env: &'static str,
            expected_map: Option<Vec<(&'static str, &'static str)>>,
            expected_err: bool,
        }
        let cases = [
            Case {
                name: "Empty",
                env: "",
                expected_map: Some(vec![]),
                expected_err: false,
            },
            Case {
                name: "DNS name",
                env: "example.com=https://matrix-client.example.com",
                expected_map: Some(vec![("example.com", "https://matrix-client.example.com")]),
                expected_err: false,
            },
            Case {
                name: "DNS name with port",
                env: "example.com=https://matrix-client.example.com:1234",
                expected_map: Some(vec![(
                    "example.com",
                    "https://matrix-client.example.com:1234",
                )]),
                expected_err: false,
            },
            Case {
                name: "IPv4",
                env: "192.168.1.100=https://matrix-client.example.com",
                expected_map: Some(vec![("192.168.1.100", "https://matrix-client.example.com")]),
                expected_err: false,
            },
            Case {
                name: "IPv4 with port",
                env: "192.168.1.100:1234=https://matrix-client.example.com",
                expected_map: Some(vec![(
                    "192.168.1.100:1234",
                    "https://matrix-client.example.com",
                )]),
                expected_err: false,
            },
            Case {
                name: "IPv6",
                env: "[2001:0db8:85a3:0000:0000:8a2e:0370:7334]=https://matrix-client.example.com",
                expected_map: Some(vec![(
                    "[2001:0db8:85a3:0000:0000:8a2e:0370:7334]",
                    "https://matrix-client.example.com",
                )]),
                expected_err: false,
            },
            Case {
                name: "IPv6 with port",
                env: "[2001:0db8:85a3:0000:0000:8a2e:0370:7334]:1234=https://matrix-client.example.com",
                expected_map: Some(vec![(
                    "[2001:0db8:85a3:0000:0000:8a2e:0370:7334]:1234",
                    "https://matrix-client.example.com",
                )]),
                expected_err: false,
            },
            Case {
                name: "Invalid value at the start",
                env: "example.com",
                expected_map: None,
                expected_err: true,
            },
            Case {
                name: "Invalid value at the end",
                env: "example.com=https://matrix-client.example.com,example.com",
                expected_map: None,
                expected_err: true,
            },
            Case {
                name: "Empty key",
                env: "=https://matrix-client.example.com",
                expected_map: None,
                expected_err: true,
            },
            Case {
                name: "Empty value",
                env: "example.com=",
                expected_map: None,
                expected_err: true,
            },
            Case {
                name: "Two DNS names",
                env: "example.com=https://matrix-client.example.com,example.org=https://matrix-client.example.org",
                expected_map: Some(vec![
                    ("example.com", "https://matrix-client.example.com"),
                    ("example.org", "https://matrix-client.example.org"),
                ]),
                expected_err: false,
            },
            Case {
                name: "Two DNS names with whitespace",
                env: " example.com = https://matrix-client.example.com , example.org = https://matrix-client.example.org ",
                expected_map: Some(vec![
                    ("example.com", "https://matrix-client.example.com"),
                    ("example.org", "https://matrix-client.example.org"),
                ]),
                expected_err: false,
            },
        ];

        for tc in cases {
            let actual = read_cs_api_url_overrides(tc.env);
            match (&tc.expected_map, tc.expected_err, &actual) {
                (Some(expected), false, Ok(actual_map)) => {
                    let expected_map: HashMap<String, CsApiUrl> = expected
                        .iter()
                        .map(|(k, v)| ((*k).to_owned(), CsApiUrl((*v).to_owned())))
                        .collect();
                    assert_eq!(
                        &expected_map, actual_map,
                        "{}: expected map {:?}, got {:?}",
                        tc.name, expected_map, actual_map
                    );
                }
                (_, true, Err(_)) => {}
                _ => panic!(
                    "{}: expected map {:?}, err {:?}, got: {:?}",
                    tc.name, tc.expected_map, tc.expected_err, actual
                ),
            }
        }
    }

    /// The app service config that the `test_parse_config` cases set up.
    fn test_app_service_config() -> AppServiceConfig {
        AppServiceConfig {
            as_token: "as_token_env_pheethiewixohp9eecheeGh".into(),
            hs_token: "hs_token_env_ahb8eiwae0viey7gee4ieNg".into(),
            hs_server_name: "example.com".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn test_parse_config() {
        struct Case {
            name: &'static str,
            env: Vec<(&'static str, &'static str)>,
            want_config: Option<Config>,
            want_err_msg: &'static str,
        }
        let cases = [
            Case {
                name: "Minimal valid config",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: false,
                    lk_jwt_bind: ":8080".into(),
                    sanity_check_interval: Duration::ZERO,
                    cs_api_url_overrides: HashMap::new(),
                    redis_url: None,
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: false,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Full config with all options",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_JWT_BIND", ":9090"),
                    (
                        "LIVEKIT_INSECURE_SKIP_VERIFY_TLS",
                        "YES_I_KNOW_WHAT_I_AM_DOING",
                    ),
                    ("LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS", "30"),
                    (
                        "LIVEKIT_CS_API_URL_OVERRIDES",
                        "matrix.com=https://matrix-client.matrix.com",
                    ),
                    ("LIVEKIT_REDIS_URL", "redis://localhost:6379"),
                    (
                        "LIVEKIT_REDIS_PASSWORD",
                        "redis_cred_ua5ahg7ahruek4sho6ateeFe",
                    ),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_CAN_UPDATE_OWN_METADATA", "true"),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: true,
                    lk_jwt_bind: ":9090".into(),
                    sanity_check_interval: Duration::from_secs(30),
                    cs_api_url_overrides: HashMap::from([(
                        "matrix.com".to_owned(),
                        CsApiUrl("https://matrix-client.matrix.com".into()),
                    )]),
                    redis_url: Some(
                        "redis://:redis_cred_ua5ahg7ahruek4sho6ateeFe@localhost:6379"
                            .parse()
                            .unwrap(),
                    ),
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: true,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Legacy port configuration",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_JWT_PORT", "9090"),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: false,
                    lk_jwt_bind: ":9090".into(),
                    sanity_check_interval: Duration::ZERO,
                    cs_api_url_overrides: HashMap::new(),
                    redis_url: None,
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: false,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Can update own metadata only enabled by true",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_CAN_UPDATE_OWN_METADATA", "yes"),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: false,
                    lk_jwt_bind: ":8080".into(),
                    sanity_check_interval: Duration::ZERO,
                    cs_api_url_overrides: HashMap::new(),
                    redis_url: None,
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: false,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Obsolete LIVEKIT_FULL_ACCESS_HOMESERVERS is ignored",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_FULL_ACCESS_HOMESERVERS", "*"),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: false,
                    lk_jwt_bind: ":8080".into(),
                    sanity_check_interval: Duration::ZERO,
                    cs_api_url_overrides: HashMap::new(),
                    redis_url: None,
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: false,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Missing app service config rejected",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                ],
                want_config: None,
                want_err_msg: APP_SERVICE_CONFIG_MISSING_MSG,
            },
            Case {
                name: "Missing required config",
                env: vec![("LIVEKIT_KEY", "test_key")],
                want_config: None,
                want_err_msg: "LIVEKIT_KEY* / LIVEKIT_SECRET* and LIVEKIT_URL must be set",
            },
            Case {
                name: "Conflicting bind configuration",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_JWT_BIND", ":9090"),
                    ("LIVEKIT_JWT_PORT", "8080"),
                ],
                want_config: None,
                want_err_msg: "LIVEKIT_JWT_BIND and LIVEKIT_JWT_PORT must not be set together",
            },
            Case {
                name: "App service tokens without hs_server_name rejected",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                ],
                want_config: None,
                want_err_msg: APP_SERVICE_CONFIG_MISSING_MSG,
            },
            Case {
                name: "Sanity check interval invalid",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS", "not-a-number"),
                ],
                want_config: None,
                want_err_msg: "LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS must be a non-negative integer, got \"not-a-number\"",
            },
            Case {
                name: "Sanity check interval zero disables",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS", "0"),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: false,
                    lk_jwt_bind: ":8080".into(),
                    sanity_check_interval: Duration::ZERO,
                    cs_api_url_overrides: HashMap::new(),
                    redis_url: None,
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: false,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Sanity check interval negative rejected",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS", "-1"),
                ],
                want_config: None,
                want_err_msg: "LIVEKIT_SANITY_CHECK_INTERVAL_SECONDS must be a non-negative integer, got \"-1\"",
            },
            Case {
                name: "Redis with no auth",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_REDIS_URL", "redis://localhost:6379"),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: false,
                    lk_jwt_bind: ":8080".into(),
                    sanity_check_interval: Duration::ZERO,
                    cs_api_url_overrides: HashMap::new(),
                    redis_url: Some("redis://localhost:6379".parse().unwrap()),
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: false,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Redis with inline auth",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    (
                        "LIVEKIT_REDIS_URL",
                        "redis://:redis_cred_ua5ahg7ahruek4sho6ateeFe@localhost:6379",
                    ),
                ],
                want_config: Some(Config {
                    key: "test_key".into(),
                    secret: "test_secret".into(),
                    lk_url: "wss://test.livekit.cloud".into(),
                    skip_verify_tls: false,
                    lk_jwt_bind: ":8080".into(),
                    sanity_check_interval: Duration::ZERO,
                    cs_api_url_overrides: HashMap::new(),
                    redis_url: Some(
                        "redis://:redis_cred_ua5ahg7ahruek4sho6ateeFe@localhost:6379"
                            .parse()
                            .unwrap(),
                    ),
                    app_service_config: test_app_service_config(),
                    can_update_own_metadata: false,
                }),
                want_err_msg: "",
            },
            Case {
                name: "Sanity check Redis URL",
                env: vec![
                    ("LIVEKIT_KEY", "test_key"),
                    ("LIVEKIT_SECRET", "test_secret"),
                    ("LIVEKIT_URL", "wss://test.livekit.cloud"),
                    ("LIVEKIT_AS_TOKEN", "as_token_env_pheethiewixohp9eecheeGh"),
                    ("LIVEKIT_HS_TOKEN", "hs_token_env_ahb8eiwae0viey7gee4ieNg"),
                    ("LIVEKIT_HS_SERVER_NAME", "example.com"),
                    ("LIVEKIT_REDIS_URL", "not-a-url"),
                ],
                want_config: None,
                want_err_msg: "Could not parse LIVEKIT_REDIS_URL: relative URL without a base",
            },
        ];

        for tc in cases {
            let vars: Vec<(&str, Option<&str>)> =
                tc.env.iter().map(|(k, v)| (*k, Some(*v))).collect();
            temp_env::with_vars(vars, || {
                let got = parse_config();

                if !tc.want_err_msg.is_empty() {
                    match got {
                        Ok(_) => panic!(
                            "{}: parse_config() ok, want err {:?}",
                            tc.name, tc.want_err_msg
                        ),
                        Err(e) => assert_eq!(
                            e, tc.want_err_msg,
                            "{}: parse_config() error mismatch",
                            tc.name
                        ),
                    }
                    return;
                }

                let got = got.unwrap_or_else(|e| {
                    panic!("{}: parse_config() unexpected error: {e}", tc.name)
                });
                // If any of the defaults change, the want_configs might need
                // updating.
                assert_eq!(Some(got), tc.want_config, "{}: config mismatch", tc.name);
            });
        }
    }

    #[test]
    fn test_redis_url_redacts_password() {
        for (input, want) in [
            ("redis://localhost:6379", "redis://localhost:6379"),
            (
                "redis://:secret@localhost:6379",
                "redis://:REDACTED@localhost:6379",
            ),
            (
                "rediss://user:secret@localhost:6379/0",
                "rediss://user:REDACTED@localhost:6379/0",
            ),
            ("redis://user@localhost:6379", "redis://user@localhost:6379"),
        ] {
            let url: RedisUrl = input.parse().unwrap();
            assert_eq!(url.to_string(), want, "Display of {input:?}");
            assert_eq!(
                format!("{url:?}"),
                format!("{want:?}"),
                "Debug of {input:?}"
            );
            assert_eq!(url.expose(), input, "expose of {input:?}");
        }

        // The whole config must be safe to print as well.
        let url: RedisUrl = "redis://:supersecret@localhost:6379".parse().unwrap();
        let config = Config {
            key: String::new(),
            secret: SecretString::default(),
            lk_url: String::new(),
            skip_verify_tls: false,
            lk_jwt_bind: String::new(),
            sanity_check_interval: Duration::ZERO,
            cs_api_url_overrides: HashMap::new(),
            redis_url: Some(url),
            app_service_config: Default::default(),
            can_update_own_metadata: false,
        };
        let debug = format!("{config:?}");
        assert!(!debug.contains("supersecret"), "password leaked: {debug}");
        assert!(debug.contains("REDACTED"), "unexpected Debug: {debug}");
    }

    /// Verify that the LiveKit secret and the app service tokens don't
    /// appear in the Debug output of the config.
    #[test]
    fn test_config_debug_redacts_secrets() {
        let config = Config {
            key: "the-key".into(),
            secret: "the-livekit-secret".into(),
            lk_url: String::new(),
            skip_verify_tls: false,
            lk_jwt_bind: String::new(),
            sanity_check_interval: Duration::ZERO,
            cs_api_url_overrides: HashMap::new(),
            redis_url: None,
            app_service_config: AppServiceConfig {
                as_token: "the-as-token".into(),
                hs_token: "the-hs-token".into(),
                hs_server_name: "example.com".into(),
                remote_can_publish_homeservers: vec![],
            },
            can_update_own_metadata: false,
        };
        for debug in [
            format!("{config:?}"),
            format!("{config:#?}"),
            format!("{:?}", config.app_service_config),
        ] {
            for leaked in ["the-livekit-secret", "the-as-token", "the-hs-token"] {
                assert!(!debug.contains(leaked), "{leaked} leaked: {debug}");
            }
            assert!(debug.contains("REDACTED"), "unexpected Debug: {debug}");
            // Non-secret fields stay visible.
            assert!(debug.contains("example.com"), "unexpected Debug: {debug}");
        }
    }

    /// Verify that a YAML syntax error in the registration file does not
    /// echo lines of the file, which may hold the tokens.
    #[test]
    fn test_registration_file_parse_error_does_not_leak_content() {
        let path = std::env::temp_dir().join(format!(
            "lk_jwt_service_test_as_registration_leak_{}.yaml",
            std::process::id()
        ));
        std::fs::write(
            &path,
            "as_token: the-as-token\nhs_token: the-hs-token\nnamespaces: [unterminated\n",
        )
        .expect("failed to write temp registration file");
        let result = temp_env::with_vars(
            [
                ("LIVEKIT_AS_REGISTRATION_FILE", Some(path.to_str().unwrap())),
                ("LIVEKIT_HS_SERVER_NAME", Some("example.com")),
            ],
            read_app_service_config,
        );
        let _ = std::fs::remove_file(path);
        let err = result.expect_err("expected a parse error");
        assert!(
            err.starts_with("Could not parse app service registration file"),
            "unexpected error: {err}"
        );
        for leaked in ["the-as-token", "the-hs-token"] {
            assert!(!err.contains(leaked), "{leaked} leaked: {err}");
        }
    }

    #[test]
    fn test_bind_addresses() {
        let tcp =
            |addrs: &[&str]| BindAddresses::Tcp(addrs.iter().map(|a| a.to_string()).collect());
        assert_eq!(bind_addresses(":8080"), tcp(&["[::]:8080", "0.0.0.0:8080"]));
        assert_eq!(bind_addresses("127.0.0.1:9090"), tcp(&["127.0.0.1:9090"]));
        assert_eq!(bind_addresses("[::1]:9090"), tcp(&["[::1]:9090"]));
        assert_eq!(
            bind_addresses("/run/lk-jwt-service.sock"),
            BindAddresses::Unix(PathBuf::from("/run/lk-jwt-service.sock"))
        );
    }
}
