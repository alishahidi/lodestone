//! Talking to a session while it works: messages from the user, and a pause between two steps.
//!
//! How Claude Code takes them was tried with 2.1.356, see decision D49.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};

use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::RunSpec;

/// Something the user says to a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Its id. A session is told each message once.
    pub id: String,
    /// The words.
    pub text: String,
}

/// What is wanted from a session.
#[derive(Debug)]
pub(crate) enum Order {
    Say(Message),
    Pause,
}

pub(crate) type Orders = mpsc::UnboundedReceiver<Order>;

/// Talks to a session while it works. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Steering {
    orders: mpsc::UnboundedSender<Order>,
}

impl Steering {
    fn new() -> (Self, Orders) {
        let (orders, taken) = mpsc::unbounded_channel();
        (Self { orders }, taken)
    }

    /// Says something. The session reads it after the step that runs now: see
    /// [`RunnerEvent::Heard`](crate::RunnerEvent::Heard). One that is about to end or to pause may never
    /// read it. False when it has ended.
    pub fn say(&self, message: Message) -> bool {
        self.orders.send(Order::Say(message)).is_ok()
    }

    /// Lets the step that runs now finish, then stops the session. It can be resumed.
    pub fn pause(&self) {
        // One that has ended needs no pause.
        let _ = self.orders.send(Order::Pause);
    }
}

/// The lines that go into a session. Dropped, it closes the way in.
pub(crate) type Input = mpsc::UnboundedSender<String>;

/// The driver's side of the conversation.
#[derive(Debug)]
pub(crate) struct Talk {
    /// `None` once nothing can be said any more.
    input: Option<Input>,
    /// What was written and not read yet, with the name it was written under.
    waiting: Vec<(String, Message)>,
    /// Every message that was said, by its id.
    said: HashSet<String>,
    /// The name of the prompt, when its repetition says nothing new.
    prompt: Option<String>,
    /// The tools that run now.
    open_tools: HashSet<String>,
    /// The session has answered something, so it can be resumed.
    has_begun: bool,
    pausing: bool,
    interrupted: bool,
}

impl Talk {
    /// Tells a session its prompt. One that takes messages gets a way to talk to it; for any other,
    /// the way in is closed after the prompt.
    pub(crate) fn start(
        input: Input,
        spec: &RunSpec,
    ) -> (Option<Steering>, Option<(Self, Orders)>) {
        if !spec.steerable {
            let _ = input.send(spec.prompt.clone());
            return (None, None);
        }
        let (steering, orders) = Steering::new();
        let talk = Self::new(input, &spec.prompt, spec.resume.is_some());
        (Some(steering), Some((talk, orders)))
    }

    /// Starts the conversation with the prompt. It goes on with an earlier one when `resumed`.
    fn new(input: Input, prompt: &str, resumed: bool) -> Self {
        let name = new_uuid();
        // A closed way in shows as a run without a result.
        let _ = input.send(user_line(&name, prompt));
        Self {
            input: Some(input),
            waiting: Vec::new(),
            said: HashSet::new(),
            prompt: (!resumed).then_some(name),
            open_tools: HashSet::new(),
            has_begun: false,
            pausing: false,
            interrupted: false,
        }
    }

    /// Follows an order, unless it comes too late.
    pub(crate) fn follow(&mut self, order: Order) {
        match order {
            Order::Pause => self.pausing = true,
            // It would start a new round after the pause.
            Order::Say(_) if self.pausing => {}
            Order::Say(message) => {
                let Some(input) = &self.input else { return };
                if self.said.insert(message.id.clone()) {
                    let name = new_uuid();
                    let _ = input.send(user_line(&name, &message.text));
                    self.waiting.push((name, message));
                }
            }
        }
    }

    pub(crate) fn tool_starts(&mut self, id: &str) {
        self.has_begun = true;
        self.open_tools.insert(id.to_owned());
    }

    pub(crate) fn tool_ends(&mut self, id: &str) {
        self.open_tools.remove(id);
    }

    pub(crate) fn has_answered(&mut self) {
        self.has_begun = true;
    }

    /// Stops the session when a pause is wanted and nothing runs. True when it was told now.
    pub(crate) fn interrupt_if_due(&mut self) -> bool {
        let due = self.pausing && !self.interrupted && self.has_begun && self.open_tools.is_empty();
        let Some(input) = self.input.as_ref().filter(|_| due) else {
            return false;
        };
        let request = json!({"type": "control_request", "request_id": "pause",
            "request": {"subtype": "interrupt"}});
        let _ = input.send(format!("{request}\n"));
        self.interrupted = true;
        true
    }

    pub(crate) fn is_interrupted(&self) -> bool {
        self.interrupted
    }

    /// A round has ended. The session is let go, unless a message waits that it reads next.
    pub(crate) fn round_ends(&mut self) {
        self.open_tools.clear();
        if self.waiting.is_empty() || self.interrupted {
            self.input = None;
        }
    }

    /// The message that was read, when `uuid` is one of ours.
    pub(crate) fn heard(&mut self, uuid: &str) -> Option<Message> {
        let at = self.waiting.iter().position(|(name, _)| name == uuid)?;
        Some(self.waiting.remove(at).1)
    }

    /// True for the repetition of a prompt that is kept already, as the packet of its run.
    pub(crate) fn is_known_prompt(&self, uuid: &str) -> bool {
        self.prompt.as_deref() == Some(uuid)
    }
}

fn user_line(uuid: &str, text: &str) -> String {
    let message = json!({"role": "user", "content": text});
    format!(
        "{}\n",
        json!({"type": "user", "uuid": uuid, "message": message})
    )
}

/// The line for the log when a message was read. Claude Code joins the texts of those that it reads
/// together, so the text is written as it was said.
pub(crate) fn heard_line(raw: &str, text: &str) -> Option<String> {
    let mut line: Value = serde_json::from_str(raw).ok()?;
    *line.get_mut("message")?.get_mut("content")? = json!(text);
    Some(format!("{line}\n"))
}

/// A random name in the form that Claude Code accepts. It must differ from all in the same session.
fn new_uuid() -> String {
    let part = || RandomState::new().hash_one(std::time::SystemTime::now());
    let (a, b) = (part(), part());
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        b >> 52,
        b & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_differ_and_have_the_right_form() {
        let names: HashSet<String> = (0..1000).map(|_| new_uuid()).collect();
        assert_eq!(names.len(), 1000);
        for name in names {
            let lengths: Vec<_> = name.split('-').map(str::len).collect();
            assert_eq!(lengths, [8, 4, 4, 4, 12], "{name}");
        }
    }
}
