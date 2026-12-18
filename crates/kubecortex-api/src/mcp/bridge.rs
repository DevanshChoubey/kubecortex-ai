//! The stdio bridge an MCP client spawns (`kubecortex-mcp-bridge`): it connects to the running app's
//! socket, sends the hello with the client's token, then copies the client's stdin to the socket
//! and the socket to stdout, line for line. Standard library only; no network, no TCP.
//!
//! The token comes from the `KUBECORTEX_MCP_TOKEN` environment variable (else `LENSAI_MCP_TOKEN`, its
//! name before the rename) or from a file of mode 0600
//! named by `--token-file`, never from the command line, where other users could read it in the
//! process list (rule D7). It is never printed.

#[cfg(unix)]
use super::jsonrpc;
#[cfg(unix)]
use std::io::{BufRead, BufReader};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The variable the token is read from.
pub const TOKEN_ENV: &str = "KUBECORTEX_MCP_TOKEN";

/// Why the bridge stopped.
#[derive(Debug, thiserror::Error)]
pub enum BridgeError {
    /// The command line was not `--socket PATH [--token-file PATH]`.
    #[error("usage: kubecortex-mcp-bridge --socket PATH [--token-file PATH]; token in {TOKEN_ENV}")]
    Usage,
    /// No token was given.
    #[error("no token: set {TOKEN_ENV} or pass --token-file")]
    NoToken,
    /// The token file can be read by other users.
    #[error("the token file must have mode 0600")]
    TokenFileMode,
    /// The token file could not be read.
    #[error("the token file could not be read: {0}")]
    TokenFile(String),
    /// Nothing listens on the socket.
    #[error(
        "the KubeCortex AI MCP server is not running at {}: open KubeCortex AI and start it in \
         Settings > AI tools > MCP server",
        .0.display()
    )]
    ServerOff(PathBuf),
    /// The app refused the token.
    #[error(
        "KubeCortex AI did not accept the token: it is wrong or was revoked. Create or rotate one \
         in Settings > AI tools > MCP server"
    )]
    NotAuthorized,
    /// The user ended the session in the app, which said why.
    #[error("KubeCortex AI ended the session: {0}")]
    Ended(String),
    /// The socket or a stream failed.
    #[error("the bridge stopped: {0}")]
    Io(String),
    /// This platform has no Unix sockets, and no other transport is built
    /// ([`crate::Api::mcp_transport`] says why).
    #[error("{}", super::transport::UNSUPPORTED_SUMMARY)]
    Unsupported,
}

#[cfg(unix)]
fn io(e: &std::io::Error) -> BridgeError {
    BridgeError::Io(e.kind().to_string())
}

fn token_file(e: &std::io::Error) -> BridgeError {
    BridgeError::TokenFile(e.kind().to_string())
}

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeArgs {
    /// The app's socket.
    pub socket: PathBuf,
    /// A file holding the token, when it is not in the environment.
    pub token_file: Option<PathBuf>,
}

impl BridgeArgs {
    /// Reads `--socket PATH` and an optional `--token-file PATH`. Anything else is refused,
    /// a `--token` flag among them.
    ///
    /// # Errors
    ///
    /// [`BridgeError::Usage`] for any other command line.
    pub fn parse(args: &[String]) -> Result<Self, BridgeError> {
        let mut socket = None;
        let mut token_file = None;
        let mut it = args.iter();
        while let Some(flag) = it.next() {
            let value = it.next().ok_or(BridgeError::Usage)?;
            match flag.as_str() {
                "--socket" if socket.is_none() => socket = Some(PathBuf::from(value)),
                "--token-file" if token_file.is_none() => token_file = Some(PathBuf::from(value)),
                _ => return Err(BridgeError::Usage),
            }
        }
        Ok(Self {
            socket: socket.ok_or(BridgeError::Usage)?,
            token_file,
        })
    }
}

/// The token: the environment's, else the file's first line. A file another user can read is
/// refused.
///
/// # Errors
///
/// [`BridgeError::NoToken`], [`BridgeError::TokenFileMode`] or [`BridgeError::TokenFile`].
pub fn token(env: Option<String>, file: Option<&Path>) -> Result<String, BridgeError> {
    if let Some(t) = env.filter(|t| !t.trim().is_empty()) {
        return Ok(t.trim().to_owned());
    }
    let path = file.ok_or(BridgeError::NoToken)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)
            .map_err(|e| token_file(&e))?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err(BridgeError::TokenFileMode);
        }
    }
    let text = std::fs::read_to_string(path).map_err(|e| token_file(&e))?;
    text.lines()
        .next()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .ok_or(BridgeError::NoToken)
}

/// The first line the bridge sends.
#[cfg(any(unix, test))]
pub(crate) fn hello_line(token: &str) -> String {
    let mut line = serde_json::json!({"lens_mcp_hello": 1, "token": token}).to_string();
    line.push('\n');
    line
}

/// Why the app closes the connection after `line`, when `line` says so: the refused hello, which
/// can only be the `first` line, or the farewell of a session the user ended. Both are errors
/// with a null id; every other line is the client's to read.
#[cfg(unix)]
fn closing(line: &[u8], first: bool) -> Option<BridgeError> {
    let value: serde_json::Value = serde_json::from_slice(line).ok()?;
    if !value.get("id")?.is_null() {
        return None;
    }
    let error = value.get("error")?;
    let code = error.get("code")?.as_i64()?;
    let message = error.get("message")?.as_str()?;
    if first && code == jsonrpc::INVALID_REQUEST && message == jsonrpc::NOT_AUTHORIZED {
        Some(BridgeError::NotAuthorized)
    } else if code == jsonrpc::DISCONNECTED {
        Some(BridgeError::Ended(message.to_owned()))
    } else {
        None
    }
}

/// Copies lines from `from` to `to` until `from` ends, or `stop` gives a reason after a line
/// was copied; it is told whether the line was the first.
#[cfg(unix)]
fn pump(
    from: impl Read,
    mut to: impl Write,
    stop: impl Fn(&[u8], bool) -> Option<BridgeError>,
) -> Result<(), BridgeError> {
    let mut first = true;
    let mut reader = BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = reader.read_until(b'\n', &mut line).map_err(|e| io(&e))?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&line).map_err(|e| io(&e))?;
        to.flush().map_err(|e| io(&e))?;
        if let Some(reason) = stop(&line, first) {
            return Err(reason);
        }
        first = false;
    }
}

/// Runs the bridge over `stdin` and `stdout` until either side closes.
///
/// # Errors
///
/// A [`BridgeError`] saying why it stopped, a refused token and a session the user ended
/// among them; the client also gets the app's own error line for those.
#[cfg(unix)]
pub fn run(
    args: &BridgeArgs,
    token: &str,
    stdin: impl Read + Send + 'static,
    stdout: impl Write,
) -> Result<(), BridgeError> {
    use std::os::unix::net::UnixStream;
    let mut stream = UnixStream::connect(&args.socket).map_err(|e| {
        // No socket, or one left behind with nobody listening.
        if matches!(
            e.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
        ) {
            BridgeError::ServerOff(args.socket.clone())
        } else {
            io(&e)
        }
    })?;
    stream
        .write_all(hello_line(token).as_bytes())
        .map_err(|e| io(&e))?;
    let writer = stream.try_clone().map_err(|e| io(&e))?;
    let _upstream = std::thread::spawn(move || {
        let result = pump(stdin, &writer, |_, _| None);
        // The client closed stdin: tell the app no more is coming.
        let _closed = writer.shutdown(std::net::Shutdown::Write);
        result
    });
    pump(&stream, stdout, closing)
}

/// No Unix sockets on this platform.
///
/// # Errors
///
/// Always [`BridgeError::Unsupported`].
#[cfg(not(unix))]
pub fn run(
    _args: &BridgeArgs,
    _token: &str,
    _stdin: impl Read + Send + 'static,
    _stdout: impl Write,
) -> Result<(), BridgeError> {
    Err(BridgeError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_token_is_never_taken_from_the_command_line() {
        // derived: rule D7 (a process's arguments are readable by other users via /proc).
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(matches!(
            BridgeArgs::parse(&args(&["--socket", "/run/x.sock", "--token", "t"])),
            Err(BridgeError::Usage)
        ));
        let ok = BridgeArgs::parse(&args(&["--socket", "/run/x.sock"])).unwrap();
        assert_eq!(ok.socket, PathBuf::from("/run/x.sock"));
        assert!(matches!(token(None, None), Err(BridgeError::NoToken)));
        assert_eq!(token(Some(" abc \n".to_owned()), None).unwrap(), "abc");
    }

    #[cfg(unix)]
    #[test]
    fn a_token_file_others_can_read_is_refused() {
        // derived: rule D7; 0600 as for the scoped kubeconfig.
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("lens-bridge-token-{}", std::process::id()));
        std::fs::write(&path, "abc\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            token(None, Some(&path)),
            Err(BridgeError::TokenFileMode)
        ));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(token(None, Some(&path)).unwrap(), "abc");
        std::fs::remove_file(&path).unwrap();
    }

    /// Runs the bridge against an app that reads the hello, sends `lines` and closes.
    #[cfg(unix)]
    fn run_against(tag: &str, lines: &'static [&'static str]) -> (String, Result<(), BridgeError>) {
        use std::io::{BufRead as _, Write as _};
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("lens-bridge-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("s");
        let listener = UnixListener::bind(&socket).unwrap();
        let app = std::thread::spawn(move || {
            let (mut stream, _addr) = listener.accept().unwrap();
            std::io::BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut String::new())
                .unwrap();
            for line in lines {
                writeln!(stream, "{line}").unwrap();
            }
        });
        let args = BridgeArgs {
            socket,
            token_file: None,
        };
        let mut out = Vec::new();
        let ended = run(&args, "s3cret-t0k", std::io::empty(), &mut out);
        app.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        (String::from_utf8(out).unwrap(), ended)
    }

    #[cfg(unix)]
    #[test]
    fn a_server_that_is_off_is_named_with_where_to_start_it() {
        // derived: connect(2): ENOENT when the socket is not there, ECONNREFUSED when its file
        // was left behind and nobody listens. Both mean the app's MCP server is not running.
        let dir = std::env::temp_dir().join(format!("lens-bridge-off-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let left_behind = dir.join("left");
        drop(std::os::unix::net::UnixListener::bind(&left_behind).unwrap());
        for socket in [dir.join("none"), left_behind] {
            let args = BridgeArgs {
                socket: socket.clone(),
                token_file: None,
            };
            let error = run(&args, "s3cret-t0k", std::io::empty(), Vec::new())
                .unwrap_err()
                .to_string();
            assert!(error.contains("MCP server is not running"), "{error}");
            assert!(
                error.contains("Settings > AI tools > MCP server"),
                "{error}"
            );
            assert!(error.contains(&socket.display().to_string()), "{error}");
            assert!(!error.contains("s3cret"), "{error}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_refused_token_reaches_the_client_and_ends_as_a_failure() {
        // derived: the hello refusal of docs/plans/ai-tools.md (one error, id null, then close),
        // in the bytes `session::hello` writes.
        let (out, ended) = run_against(
            "refused",
            &[r#"{"error":{"code":-32600,"message":"not authorized"},"id":null,"jsonrpc":"2.0"}"#],
        );
        assert!(out.contains("not authorized"), "{out}");
        let error = ended.unwrap_err().to_string();
        assert!(error.contains("did not accept the token"), "{error}");
        assert!(!error.contains("s3cret"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn a_session_the_user_ended_is_a_failure_with_the_reason() {
        // derived: the farewell `session::serve` writes when a token is revoked (id null).
        let (out, ended) = run_against(
            "ended",
            &[
                r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
                r#"{"error":{"code":-32003,"message":"the token was revoked"},"id":null,"jsonrpc":"2.0"}"#,
            ],
        );
        assert_eq!(out.lines().count(), 2);
        let error = ended.unwrap_err().to_string();
        assert!(error.contains("the token was revoked"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn other_errors_are_the_clients_to_read_and_do_not_end_the_bridge() {
        // derived: JSON-RPC 2.0 section 5.1: an unreadable message is also answered with id null
        // (-32700, -32600 "Invalid Request"), and the session goes on.
        let (out, ended) = run_against(
            "other",
            &[
                r#"{"error":{"code":-32600,"message":"Invalid Request"},"id":null,"jsonrpc":"2.0"}"#,
                r#"{"error":{"code":-32600,"message":"not authorized"},"id":7,"jsonrpc":"2.0"}"#,
                r#"{"jsonrpc":"2.0","id":2,"result":{}}"#,
            ],
        );
        assert_eq!(out.lines().count(), 3);
        ended.unwrap();
    }

    #[test]
    fn a_missing_token_file_is_named_as_the_token_file() {
        let path = std::env::temp_dir().join(format!("lens-bridge-none-{}", std::process::id()));
        let error = token(None, Some(&path)).unwrap_err().to_string();
        assert!(error.contains("token file"), "{error}");
    }

    #[test]
    fn the_hello_is_one_json_line() {
        // derived: this design's hello (docs/plans/ai-tools.md).
        let line = hello_line("t0k");
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
        let v: serde_json::Value = serde_json::from_str(line.trim()).unwrap();
        assert_eq!(v["lens_mcp_hello"], 1);
    }

    /// derived (channels reference, read 2026-12-09: Claude Code spawns the channel server over
    /// stdio, so the bridge is what Claude Code talks to): a line the app writes without being
    /// asked, such as a `notifications/claude/channel` event, reaches the client's stdout
    /// unchanged and in order, and the hello is the first thing the app reads.
    #[cfg(unix)]
    #[test]
    fn a_line_the_app_sends_unasked_reaches_stdout_unchanged() {
        use std::io::{BufRead as _, Write as _};
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("lens-bridge-push-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("s");
        let listener = UnixListener::bind(&socket).unwrap();
        let event =
            r#"{"jsonrpc":"2.0","method":"notifications/claude/channel","params":{"content":"x"}}"#;
        let app = std::thread::spawn(move || {
            let (mut stream, _addr) = listener.accept().unwrap();
            let mut hello = String::new();
            std::io::BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut hello)
                .unwrap();
            writeln!(stream, "{event}").unwrap();
            writeln!(stream, "{event}").unwrap();
            hello
        });
        let args = BridgeArgs {
            socket,
            token_file: None,
        };
        let mut out = Vec::new();
        run(&args, "t0k", std::io::empty(), &mut out).unwrap();
        let hello = app.join().unwrap();
        assert_eq!(hello, hello_line("t0k"));
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("{event}\n{event}\n")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
