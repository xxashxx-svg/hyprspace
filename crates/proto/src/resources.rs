// What HyprSpace and the processes it started use right now, for Settings, Resources. Read on
// this computer only; threads running on another computer aren't in it.

use serde::{Deserialize, Serialize};

use crate::wire::SessionId;

/// What a group of processes uses. CPU is a share of the whole machine, so every core busy is 100.
/// Read and write are bytes per second since the last reading.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Load {
    pub cpu: f32,
    pub memory: u64,
    pub read: u64,
    pub write: u64,
    pub processes: u32,
}

impl Load {
    pub fn add(&mut self, other: &Load) {
        self.cpu += other.cpu;
        self.memory += other.memory;
        self.read += other.read;
        self.write += other.write;
        self.processes += other.processes;
    }
}

/// A port a session's process listens on, such as a dev server an agent started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub port: u16,
    pub pid: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    /// HyprSpace's own process and the ones it started that belong to no session: the terminal
    /// hosts, and short helpers like the one that names threads.
    pub app: Load,
    /// Each session's shell or CLI, with everything under it.
    pub sessions: Vec<(SessionId, Load)>,
    /// The whole machine.
    pub machine_cpu: f32,
    pub machine_memory: u64,
    pub machine_free: u64,
}

/// What this computer runs short of right now. Each is set only while it is short: the memory
/// or disk left in bytes, or the CPU's use in percent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Strain {
    pub memory: Option<u64>,
    pub disk: Option<u64>,
    pub cpu: Option<u8>,
}

impl Strain {
    pub fn any(&self) -> bool {
        self.memory.is_some() || self.disk.is_some() || self.cpu.is_some()
    }
}

impl Resources {
    pub fn total(&self) -> Load {
        let mut total = self.app;
        for (_, load) in &self.sessions {
            total.add(load);
        }
        total
    }
}
