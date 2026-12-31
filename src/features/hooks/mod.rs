//! Compiled-in, metadata-only adapters. Neither hook input nor a user config
//! can register a provider, report a percentage, or provide a launch URL.
mod native;
mod origin;
pub(crate) use origin::{codex_mcp, disallowed};
mod setup;
mod stream;
use serde::{Deserialize, Serialize};
use std::{
    env,
    io::{self, Read},
    path::Path,
};
pub use stream::{Stream, MAILBOX};

use crate::shared::client::Client;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    SessionStart,
    Start,
    Activity,
    ToolStart,
    ToolEnd,
    Waiting,
    Success,
    Failed,
    Cancelled,
    Stopped,
}
#[derive(Debug)]
struct Event {
    session: String,
    turn: Option<String>,
    phase: Phase,
    tool_id: Option<String>,
}

// Compile-time extension point for native clients.
// Implement only the native codec here. The common launcher checks provenance
// and reduces all IDs before storage. No raw input is forwarded to the UI.
trait Adapter {
    fn decode(&self, input: &[u8]) -> Option<Event>;
    fn reply(&self, input: &[u8]) -> &'static str;
}
impl Adapter for Client {
    fn decode(&self, input: &[u8]) -> Option<Event> {
        native::parse(*self, input)
    }
    fn reply(&self, input: &[u8]) -> &'static str {
        native::response(*self, input)
    }
}

fn client(args: &[String]) -> io::Result<Client> {
    args.get(2).and_then(|s| Client::parse(s)).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Supported clients: antigravity, grok, grok-desktop, qwen, kimi (preview only)",
        )
    })
}

pub fn configure(args: &[String]) -> io::Result<()> {
    let c = client(args)?;
    let exe = env::current_exe()?;
    match args[1].as_str() {
        "--hooks-config" if c == Client::Kimi && args.len() == 3 => {
            print!("{}", setup::kimi_toml(&exe)?);
        }
        "--hooks-config" if args.len() == 3 => println!(
            "{}",
            serde_json::to_string_pretty(&setup::snippet(c, &exe)?)?
        ),
        "--install-hooks" | "--remove-hooks" if args.len() == 4 => {
            let path =
                setup::configure(c, &exe, Path::new(&args[3]), args[1] == "--install-hooks")?;
            println!("{}", path.display())
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Provide a client and one project directory for install/remove.",
            ))
        }
    }
    Ok(())
}

// A rejected or unavailable observer must never abort the user's command.
// Diagnostics go only to stderr, never back into the agent's conversation.
pub fn run(args: &[String]) -> io::Result<()> {
    let client = client(args)?;
    if args.len() != 3 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Unexpected hook arguments",
        ));
    }
    const MAX: u64 = 4 * 1024 * 1024;
    let mut buf = Vec::new();
    io::stdin().lock().take(MAX + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > MAX {
        // Drain large tool results without retaining them or closing the pipe.
        let _ = io::copy(&mut io::stdin().lock(), &mut io::sink());
        if matches!(client, Client::Kimi | Client::Qwen) {
            return Ok(());
        } else if client == Client::GrokDesktop {
            println!(r#"{{"continue":true}}"#)
        } else {
            println!("{{}}")
        }
        return Ok(());
    }
    let input = buf.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&buf);
    if let Some(event) = client.decode(input).filter(|ev| origin::allows(client, ev)) {
        let _ = stream::send(&crate::infrastructure::storage::profile(), client, event);
    }
    let reply = client.reply(input);
    if !reply.is_empty() {
        println!("{reply}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_generic_client_or_claude_code() {
        for name in [
            "claude",
            "claude-code",
            "claude_code",
            "anthropic",
            "generic",
            "other",
            "grok/../claude",
            "qwen-api",
            "opencode",
            "",
        ] {
            assert!(Client::parse(name).is_none());
        }
        for c in Client::ALL {
            assert_eq!(Client::parse(c.slug()), Some(c));
            assert!(c
                .decode(br#"{"event":"progress","client":"claude-code","percent":100}"#)
                .is_none());
        }
    }
}
