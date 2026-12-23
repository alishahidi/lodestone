//! What a program started, and what listens on a port, as Linux tells it in `/proc`. Nothing on other systems.

use std::collections::HashMap;
use std::path::Path;

/// A process, and when it began: its number is given to another one later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Process {
    pub id: u32,
    parent: u32,
    group: u32,
    began: u64,
}

impl Process {
    /// Whether it is still the same one.
    pub(crate) fn is_there(&self) -> bool {
        read(self.id).is_some_and(|now| now.began == self.began)
    }
}

fn read(id: u32) -> Option<Process> {
    let stat = std::fs::read_to_string(format!("/proc/{id}/stat")).ok()?;
    // Its name stands in brackets and can hold anything.
    let rest = stat.rsplit_once(") ")?.1;
    let parts: Vec<&str> = rest.split(' ').collect();
    if parts.first() == Some(&"Z") {
        return None;
    }
    let number = |n: usize| parts.get(n)?.parse::<u64>().ok();
    Some(Process {
        id,
        parent: u32::try_from(number(1)?).ok()?,
        group: u32::try_from(number(2)?).ok()?,
        began: number(19)?,
    })
}

/// The process group that `leader` leads, and everything that one of them started, also when that has a group of its own.
pub(crate) fn family(leader: u32) -> Vec<Process> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let ids = entries.filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok());
    let mut others: Vec<Process> = ids.filter_map(read).collect();
    let mut found: Vec<Process> = Vec::new();
    loop {
        let is_ours = |p: &Process| {
            p.id == leader || p.group == leader || found.iter().any(|f| f.id == p.parent)
        };
        let (ours, rest): (Vec<_>, Vec<_>) = others.into_iter().partition(is_ours);
        if ours.is_empty() {
            return found;
        }
        found.extend(ours);
        others = rest;
    }
}

/// Whether only processes of this family listen on a port of this computer. `None` when that cannot be told here.
pub(crate) fn owns_port(leader: u32, port: u16) -> Option<bool> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let mut listening: HashMap<String, bool> = HashMap::new();
    for table in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let text = std::fs::read_to_string(table).unwrap_or_default();
        for line in text.lines().skip(1) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            // 0A is a socket that listens.
            let [_, local, _, "0A", _, _, _, _, _, inode, ..] = parts[..] else {
                continue;
            };
            let at = local.rsplit_once(':').map(|(_, p)| p);
            if at.and_then(|p| u16::from_str_radix(p, 16).ok()) == Some(port) {
                listening.insert(format!("socket:[{inode}]"), false);
            }
        }
    }
    for process in family(leader) {
        let folder = format!("/proc/{}/fd", process.id);
        for entry in std::fs::read_dir(Path::new(&folder)).into_iter().flatten() {
            let target = entry.and_then(|e| std::fs::read_link(e.path()));
            if let Some(ours) = target
                .ok()
                .and_then(|t| listening.get_mut(t.to_string_lossy().as_ref()))
            {
                *ours = true;
            }
        }
    }
    Some(!listening.is_empty() && listening.values().all(|ours| *ours))
}
