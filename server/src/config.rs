//! Settings from the environment, and what is wrong with them.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Where settings are read from. Tests pass their own.
pub type Env = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Reads an environment variable. One that is set to nothing counts as unset,
/// because that is what an empty line in a form or a `.env` file means.
pub fn environment(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

/// The names of the variables with a user and a password for the database, from
/// the most to the least powerful. Any of them will do.
pub const ROOT_LOGIN: [&str; 2] = ["SURREAL_ROOT_USER", "SURREAL_ROOT_PASS"];
pub const NAMESPACE_LOGIN: [&str; 2] = ["SURREAL_NAMESPACE_USER", "SURREAL_NAMESPACE_PASS"];
pub const DATABASE_LOGIN: [&str; 2] = ["SURREAL_USERNAME", "SURREAL_PASSWORD"];
/// Another spelling of [`DATABASE_LOGIN`].
pub const DATABASE_LOGIN_SHORT: [&str; 2] = ["SURREAL_USER", "SURREAL_PASS"];

/// A user and a password, if both are set.
pub fn login(env: &Env, [user, password]: [&str; 2]) -> Option<(String, String)> {
    Some((env(user)?, env(password)?))
}

/// Whether visitors use this server. `RUST_ENV` says so. Without it, a release
/// build is taken to be in production, so that forgetting it is safe.
pub fn is_production(env: &Env) -> bool {
    env("RUST_ENV").map_or(!cfg!(debug_assertions), |mode| mode.trim() == "production")
}

/// What is wrong with the settings.
#[derive(Debug, Default, PartialEq)]
pub struct Problems {
    /// The server must not start with these.
    pub fatal: Vec<String>,
    /// Something won't work.
    pub errors: Vec<String>,
    /// Probably not what was meant.
    pub warnings: Vec<String>,
}

pub fn check(env: &Env, is_production: bool) -> Problems {
    let mut problems = Problems::default();

    let logins = [
        ROOT_LOGIN,
        NAMESPACE_LOGIN,
        DATABASE_LOGIN,
        DATABASE_LOGIN_SHORT,
    ];
    let allows_anonymous = env("SURREAL_ALLOW_ANONYMOUS")
        .is_some_and(|value| ["1", "true"].contains(&value.trim().to_lowercase().as_str()));
    if !logins.iter().any(|names| login(env, *names).is_some()) {
        let text = "No login for the database. Set both of SURREAL_ROOT_USER and \
                    SURREAL_ROOT_PASS, of SURREAL_NAMESPACE_USER and SURREAL_NAMESPACE_PASS, \
                    or of SURREAL_USERNAME and SURREAL_PASSWORD.";
        if is_production && !allows_anonymous {
            problems.fatal.push(text.to_string());
        } else {
            problems.warnings.push(text.to_string());
        }
    }
    if is_production {
        for [_, name] in logins {
            if env(name).is_some_and(|password| password.len() < 8) {
                problems
                    .warnings
                    .push(format!("{name} is shorter than 8 characters."));
            }
        }
        for name in ["SURREAL_NS", "SURREAL_DB"] {
            if env(name).is_none() {
                problems
                    .warnings
                    .push(format!("{name} is not set. Using \"rustblog\"."));
            }
        }
    }

    let unset: Vec<_> = ["SMTP_HOST", "SMTP_USER", "SMTP_PASSWORD"]
        .into_iter()
        .filter(|name| env(name).is_none())
        .collect();
    if !unset.is_empty() {
        problems.warnings.push(format!(
            "The contact form can't send messages. Not set: {}.",
            unset.join(", ")
        ));
    }
    if env("SMTP_USER").is_some_and(|user| !user.contains('@')) {
        problems.errors.push(
            "The contact form can't send messages: SMTP_USER is not an email address.".to_string(),
        );
    }
    problems
}

/// Where to listen. `configured` has `LEPTOS_SITE_ADDR` in it, if that is set.
/// Otherwise a hosting platform may choose the `PORT`, and a release build
/// listens where such a platform looks for it.
pub fn site_address(env: &Env, configured: SocketAddr, is_release: bool) -> SocketAddr {
    let everywhere = |port| SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);
    if env("LEPTOS_SITE_ADDR").is_some() {
        return configured;
    }
    match env("PORT").map(|port| port.trim().parse()) {
        Some(Ok(port)) => everywhere(port),
        Some(Err(error)) => {
            tracing::error!(%error, "PORT is not a port number, so it is ignored");
            configured
        }
        None if is_release => everywhere(8080),
        None => configured,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// An environment with only these variables in it.
    pub fn with(
        variables: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Option<String> {
        move |name| {
            let (_, value) = variables.iter().find(|(key, _)| *key == name)?;
            Some((*value).to_string())
        }
    }

    const SMTP: [(&str, &str); 3] = [
        ("SMTP_HOST", "smtp.example.com"),
        ("SMTP_USER", "ada@example.com"),
        ("SMTP_PASSWORD", "long-enough"),
    ];

    #[test]
    fn only_rust_env_overrides_the_kind_of_build() {
        assert!(is_production(&with(&[("RUST_ENV", "production")])));
        assert!(!is_production(&with(&[("RUST_ENV", "development")])));
        assert_eq!(is_production(&with(&[])), !cfg!(debug_assertions));
    }

    #[test]
    fn production_needs_one_complete_login_of_any_kind() {
        let fatal = |env: &Env| check(env, true).fatal.len();
        assert_eq!(fatal(&with(&[])), 1);
        assert_eq!(fatal(&with(&[("SURREAL_ROOT_USER", "root")])), 1);
        assert_eq!(fatal(&with(&[("SURREAL_ALLOW_ANONYMOUS", "true")])), 0);
        assert_eq!(fatal(&with(&[("SURREAL_ALLOW_ANONYMOUS", "false")])), 1);
        for names in [
            ROOT_LOGIN,
            NAMESPACE_LOGIN,
            DATABASE_LOGIN,
            DATABASE_LOGIN_SHORT,
        ] {
            let env = move |name: &str| names.contains(&name).then(|| "long-enough".to_string());
            assert_eq!(fatal(&env), 0, "{names:?}");
        }
        assert!(check(&with(&[]), false).fatal.is_empty());
    }

    #[test]
    fn mail_problems_are_reported_but_never_fatal() {
        let complete = with(&SMTP);
        let mail = |problems: Problems| {
            assert_eq!(problems.fatal, check(&with(&SMTP), true).fatal);
            let is_mail = |text: &&String| text.contains("contact form");
            (
                problems.errors.iter().filter(is_mail).count(),
                problems.warnings.iter().filter(is_mail).count(),
            )
        };
        assert_eq!(mail(check(&complete, true)), (0, 0));
        assert_eq!(mail(check(&with(&[]), true)), (0, 1));
        let no_address = move |name: &str| match name {
            "SMTP_USER" => Some("ada".to_string()),
            _ => complete(name),
        };
        assert_eq!(mail(check(&no_address, true)), (1, 0));
    }

    #[test]
    fn passwords_do_not_appear_in_problems() {
        let env = with(&[
            ("SURREAL_ROOT_USER", "root"),
            ("SURREAL_ROOT_PASS", "hunt2"),
        ]);
        let problems = check(&env, true);
        assert!(
            problems
                .warnings
                .iter()
                .any(|w| w.contains("SURREAL_ROOT_PASS"))
        );
        assert!(!format!("{problems:?}").contains("hunt2"));
    }

    #[test]
    fn the_address_is_the_configured_one_unless_the_host_chooses() {
        let configured: SocketAddr = "127.0.0.1:3007".parse().unwrap();
        let address = |env: &Env, release| site_address(env, configured, release).to_string();
        let both = with(&[("LEPTOS_SITE_ADDR", "127.0.0.1:3007"), ("PORT", "9")]);
        assert_eq!(address(&both, true), "127.0.0.1:3007");
        assert_eq!(address(&with(&[("PORT", "9000")]), false), "0.0.0.0:9000");
        assert_eq!(address(&with(&[("PORT", "nope")]), false), "127.0.0.1:3007");
        assert_eq!(address(&with(&[]), false), "127.0.0.1:3007");
        assert_eq!(address(&with(&[]), true), "0.0.0.0:8080");
    }
}
