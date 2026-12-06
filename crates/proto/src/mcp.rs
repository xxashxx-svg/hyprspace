// Requests for Settings' MCP servers view: what each agent has, and adding or removing one
// through the agent's own CLI.

use serde::{Deserialize, Serialize};

use crate::Agent;

/// A server as its agent has it. `target` is its command line or its link; what it is given in
/// its environment or headers is never read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub name: String,
    pub target: String,
    /// Reached over HTTP instead of started as a process.
    pub remote: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum McpCommand {
    /// Answered with one `Servers` per agent.
    List,
    /// `target` is a link, or a command and its arguments. Answered with `Done`, then fresh
    /// `Servers`.
    Add {
        agent: Agent,
        name: String,
        target: String,
    },
    /// Answered like `Add`.
    Remove { agent: Agent, name: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum McpEvent {
    Servers {
        agent: Agent,
        servers: Result<Vec<McpServer>, String>,
    },
    /// An add or remove finished. `error` is user-facing.
    Done { error: Option<String> },
}
