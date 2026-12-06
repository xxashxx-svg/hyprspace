//! Types shared across the engine boundary. The UI and the engine only ever exchange what is
//! defined here, so neither this crate nor the engine may depend on GPUI.
//!
//! `wire` holds the commands and events that cross the channel, `run` what a structured session
//! starts with and reports, `state` what the app keeps between runs; the other modules hold the
//! domain records those messages (and the engine's library calls) carry. Words follow docs/internals/glossary.md.

pub mod agent_update;
pub mod agents;
pub mod channel;
pub mod folder;
pub mod git;
pub mod mcp;
pub mod pane;
pub mod peer;
pub mod phone;
pub mod resources;
pub mod run;
pub mod schedule;
pub mod skills;
pub mod state;
pub mod update;
pub mod usage;
pub mod wire;

pub use agent_update::{AgentUpdateCommand, AgentUpdateEvent};
pub use agents::{Agent, AgentState, SubAgent};
pub use channel::{Client, Events};
pub use folder::{FolderCommand, FolderEvent, Opener};
pub use mcp::{McpCommand, McpEvent};
pub use pane::Pane;
pub use peer::{PeerCommand, PeerEvent};
pub use phone::{PhoneCommand, PhoneEvent};
pub use run::{
    Answer, CommandInfo, Delegation, Goal, Launch, Permission, Prompt, Rewind, RunEvent, RunStatus,
    Task, TaskKind, Tool,
};
pub use skills::{SkillCommand, SkillEvent};
pub use state::{
    AppState, Cite, Draft, Entry, NotifyPrefs, SettleAfter, Snooze, Space, SpaceIcon, Thread,
    ThreadKind,
};
pub use update::{UpdateCommand, UpdateEvent};
pub use usage::{UsageCommand, UsageEvent};
pub use wire::{Command, Event, SessionId};
