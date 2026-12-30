//! Connecting to SurrealDB, and staying connected.

use crate::config::{
    DATABASE_LOGIN, DATABASE_LOGIN_SHORT, Env, NAMESPACE_LOGIN, ROOT_LOGIN, login,
};
use app::db::{self, Client, is_temporary, within_deadline};
use shared_utils::{RetryConfig, retry_async};
use std::time::Duration;
use surrealdb::Surreal;
use surrealdb::engine::remote::ws::{Ws, Wss};
use surrealdb::opt::auth::{Database, Namespace, Root};

/// Longest that connecting may take, retries included. A server that accepts
/// the connection and then says nothing would otherwise be waited for forever.
const CONNECT_DEADLINE: Duration = Duration::from_secs(60);

/// Pause between two attempts to connect.
const CONNECT_PAUSE: Duration = Duration::from_secs(5);

/// How often [`watch`] asks whether the database still answers, how long it
/// waits for that, and after how many failures in a row it connects anew.
const CHECK_INTERVAL: Duration = Duration::from_secs(30);
const CHECK_DEADLINE: Duration = Duration::from_secs(10);
const CHECK_FAILURES: u32 = 3;

/// Whether a protocol name asks for encryption. Only the two plain ones do not,
/// so a misspelled name never sends the password in the clear.
fn is_encrypted(protocol: &str) -> bool {
    !["http", "ws"]
        .iter()
        .any(|plain| protocol.eq_ignore_ascii_case(plain))
}

/// Whether to encrypt, and the host and port to connect to.
///
/// These come from `SURREAL_ADDRESS` (or `SURREAL_URL`), or else from
/// `SURREAL_HOST` and `SURREAL_PROTOCOL`. The connection is a WebSocket
/// whatever the protocol, so that only decides about encryption.
fn address(env: &Env) -> Option<(bool, String)> {
    let address = env("SURREAL_ADDRESS")
        .or_else(|| env("SURREAL_URL"))
        .or_else(|| env("SURREAL_HOST"))
        .unwrap_or_else(|| "127.0.0.1:8000".to_string());
    let protocol = env("SURREAL_PROTOCOL").unwrap_or_else(|| "http".to_string());
    let (protocol, rest) = address
        .trim()
        .split_once("://")
        .unwrap_or((protocol.trim(), address.trim()));
    let host = rest.split('/').next()?.trim();
    (!host.is_empty()).then(|| (is_encrypted(protocol), host.to_string()))
}

/// Opens a connection that is signed in and has its database selected.
async fn open(env: &Env) -> Result<Surreal<Client>, db::Error> {
    let (encrypted, host) = address(env).ok_or_else(|| {
        surrealdb::Error::configuration("The address of the database has no host".to_string(), None)
    })?;
    // The capacity bounds how many queries wait while the connection is down.
    let db = if encrypted {
        Surreal::new::<Wss>(host).with_capacity(1).await?
    } else {
        Surreal::new::<Ws>(host).with_capacity(1).await?
    };
    let namespace = env("SURREAL_NS").unwrap_or_else(|| "rustblog".to_string());
    let database = env("SURREAL_DB").unwrap_or_else(|| "rustblog".to_string());
    sign_in(&db, env, &namespace, &database).await?;
    db.use_ns(namespace).use_db(database).await?;
    Ok(db)
}

/// Signs in with the first login that is set and accepted. Without any, the
/// connection stays anonymous, which `config::check` has allowed.
async fn sign_in(
    db: &Surreal<Client>,
    env: &Env,
    namespace: &str,
    database: &str,
) -> Result<(), db::Error> {
    let mut refused = Ok(());
    if let Some((username, password)) = login(env, ROOT_LOGIN) {
        match db.signin(Root { username, password }).await {
            Ok(_) => return Ok(()),
            Err(error) => refused = Err(login_refused(ROOT_LOGIN, error)),
        }
    }
    if let Some((username, password)) = login(env, NAMESPACE_LOGIN) {
        let namespace = namespace.to_string();
        let login = Namespace {
            namespace,
            username,
            password,
        };
        match db.signin(login).await {
            Ok(_) => return Ok(()),
            Err(error) => refused = Err(login_refused(NAMESPACE_LOGIN, error)),
        }
    }
    let database_login = login(env, DATABASE_LOGIN).or_else(|| login(env, DATABASE_LOGIN_SHORT));
    if let Some((username, password)) = database_login {
        let login = Database {
            namespace: namespace.to_string(),
            database: database.to_string(),
            username,
            password,
        };
        match db.signin(login).await {
            Ok(_) => return Ok(()),
            Err(error) => refused = Err(login_refused(DATABASE_LOGIN, error)),
        }
    }
    refused
}

fn login_refused([user, password]: [&str; 2], error: surrealdb::Error) -> db::Error {
    tracing::error!(%error, "The database refused the login in {user} and {password}");
    error.into()
}

/// Connects to the database, however long it takes.
pub async fn connect(env: &Env) -> Surreal<Client> {
    loop {
        let attempt = retry_async("connect", RetryConfig::new(100, 5, 5), is_temporary, || {
            open(env)
        });
        if let Ok(connection) = within_deadline("connect", CONNECT_DEADLINE, attempt).await {
            tracing::info!("Connected to the database");
            return connection;
        }
        tokio::time::sleep(CONNECT_PAUSE).await;
    }
}

/// Replaces the connection when it has stopped working. The client returns by
/// itself after most outages, but not after all of them.
pub async fn watch(db: db::Database, env: &Env) {
    let mut failures = 0;
    loop {
        tokio::time::sleep(CHECK_INTERVAL).await;
        let connection = db.current();
        let answer = within_deadline("check", CHECK_DEADLINE, async {
            connection.query("RETURN true").await?.check()?;
            Ok(())
        });
        match answer.await {
            Ok(()) => failures = 0,
            Err(error) => {
                failures += 1;
                tracing::warn!(%error, failures, "The database doesn't answer");
            }
        }
        if failures >= CHECK_FAILURES {
            db.replace(connect(env).await);
            failures = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::tests::with;

    #[test]
    fn addresses_are_read_in_every_form() {
        let found = |variables| address(&with(variables));
        let plain = |host: &str| Some((false, host.to_string()));
        let encrypted = |host: &str| Some((true, host.to_string()));
        assert_eq!(found(&[]), plain("127.0.0.1:8000"));
        assert_eq!(
            found(&[("SURREAL_ADDRESS", "10.0.0.1:80")]),
            plain("10.0.0.1:80")
        );
        assert_eq!(
            found(&[("SURREAL_ADDRESS", " ws://10.0.0.1:80/rpc ")]),
            plain("10.0.0.1:80")
        );
        assert_eq!(
            found(&[("SURREAL_URL", "wss://example.com:8443/rpc")]),
            encrypted("example.com:8443")
        );
        assert_eq!(
            found(&[("SURREAL_HOST", "https://example.com/")]),
            encrypted("example.com")
        );
        assert_eq!(
            found(&[("SURREAL_HOST", "example.com"), ("SURREAL_PROTOCOL", "wss")]),
            encrypted("example.com")
        );
        assert_eq!(found(&[("SURREAL_ADDRESS", "http:///rpc")]), None);
    }

    #[test]
    fn only_http_and_ws_are_unencrypted() {
        assert!(["http", "ws", "WS"].iter().all(|p| !is_encrypted(p)));
        assert!(
            ["https", "wss", "HTTPS", "htps"]
                .iter()
                .all(|p| is_encrypted(p))
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_dead_connection_is_replaced_after_three_failures() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let env = move |name: &str| (name == "SURREAL_ADDRESS").then(|| host.clone());
        let start = tokio::time::Instant::now();
        tokio::select! {
            () = watch(db::Database::new(Surreal::init()), &env) => unreachable!(),
            accepted = listener.accept() => drop(accepted.unwrap()),
        }
        assert!(start.elapsed() >= CHECK_INTERVAL * CHECK_FAILURES);
    }

    /// Production connects over `wss`. This fails if the client is built without
    /// TLS, and panics if rustls cannot pick a crypto provider.
    #[tokio::test]
    async fn encrypted_connections_are_supported() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let (connection, hello) = tokio::join!(Surreal::new::<Wss>(host), async {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut first_byte = [0];
            tokio::io::AsyncReadExt::read_exact(&mut socket, &mut first_byte)
                .await
                .unwrap();
            first_byte[0]
        });
        assert_eq!(hello, 0x16, "a TLS handshake starts with this byte");
        assert!(connection.is_err());
    }
}
