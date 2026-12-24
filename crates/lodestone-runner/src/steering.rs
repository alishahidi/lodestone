//! Talking to a session while it works: messages from the user, and a pause between two steps.
//!
//! How Claude Code takes them was tried with 2.1.356, see decision D49.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};

use base64::prelude::{Engine, BASE64_STANDARD};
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
    /// The name of the prompt. It is kept as the packet of its run, so its repetition says nothing new.
    prompt: String,
    /// The tools that run now, each with the call of the subagent that uses it.
    open_tools: HashMap<String, Option<String>>,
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
            let prompt = match spec.attachments.is_empty() {
                true => spec.prompt.clone(),
                false => prompt_line(spec, None),
            };
            let _ = input.send(prompt);
            return (None, None);
        }
        let (steering, orders) = Steering::new();
        let talk = Self::new(input, spec);
        (Some(steering), Some((talk, orders)))
    }

    /// Starts the conversation with the prompt.
    fn new(input: Input, spec: &RunSpec) -> Self {
        let name = new_uuid();
        // A closed way in shows as a run without a result.
        let line = match spec.attachments.is_empty() {
            true => user_line(&name, &spec.prompt),
            false => prompt_line(spec, Some(&name)),
        };
        let _ = input.send(line);
        Self {
            input: Some(input),
            waiting: Vec::new(),
            said: HashSet::new(),
            prompt: name,
            open_tools: HashMap::new(),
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

    /// A tool starts, also one of a subagent: `parent` is the call that started that one.
    pub(crate) fn tool_starts(&mut self, id: &str, parent: Option<&str>) {
        self.has_begun = true;
        self.open_tools
            .insert(id.to_owned(), parent.map(str::to_owned));
    }

    /// A tool has ended. With a subagent end the tools it still used: one that was stopped never
    /// says so, and a pause would wait for ever.
    pub(crate) fn tool_ends(&mut self, id: &str) {
        let mut ended = vec![id.to_owned()];
        while let Some(id) = ended.pop() {
            self.open_tools.remove(&id);
            let of_it = |(_, parent): &(&String, &Option<String>)| parent.as_ref() == Some(&id);
            ended.extend(
                self.open_tools
                    .iter()
                    .filter(of_it)
                    .map(|(id, _)| id.clone()),
            );
        }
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

    /// A round has ended. The session is let go, unless it `goes_on` by itself or a message waits
    /// that it reads next.
    pub(crate) fn round_ends(&mut self, goes_on: bool) {
        if goes_on {
            // Subagents still use theirs.
            self.open_tools.retain(|_, parent| parent.is_some());
        } else {
            self.open_tools.clear();
        }
        if self.interrupted || (self.waiting.is_empty() && !goes_on) {
            self.input = None;
        }
    }

    /// The message that was read, when `uuid` is one of ours.
    pub(crate) fn heard(&mut self, uuid: &str) -> Option<Message> {
        let at = self.waiting.iter().position(|(name, _)| name == uuid)?;
        Some(self.waiting.remove(at).1)
    }

    /// True for the repetition of the prompt.
    pub(crate) fn is_known_prompt(&self, uuid: &str) -> bool {
        self.prompt == uuid
    }
}

/// The prompt with its pictures and PDFs, each below its name.
fn prompt_line(spec: &RunSpec, uuid: Option<&str>) -> String {
    let mut parts = vec![json!({"type": "text", "text": spec.prompt})];
    for attachment in &spec.attachments {
        let kind = match attachment.media_type.starts_with("image/") {
            true => "image",
            false => "document",
        };
        let data = BASE64_STANDARD.encode(&attachment.bytes);
        let source = json!({"type": "base64", "media_type": attachment.media_type, "data": data});
        parts.push(json!({"type": "text", "text": format!("{}:", attachment.name)}));
        parts.push(json!({"type": kind, "source": source}));
    }
    let message = json!({"role": "user", "content": parts});
    let mut line = json!({"type": "user", "message": message});
    if let Some(uuid) = uuid {
        line["uuid"] = json!(uuid);
    }
    format!("{line}\n")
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
    fn pictures_and_pdfs_stand_below_their_names() {
        let mut spec = RunSpec::new("/p", "Read this.");
        for (name, media_type) in [("a.png", "image/png"), ("b.pdf", "application/pdf")] {
            spec.attachments.push(crate::Attachment {
                name: name.into(),
                media_type: media_type.into(),
                bytes: b"abc".to_vec(),
            });
        }
        let (input, mut said) = mpsc::unbounded_channel();
        assert!(matches!(Talk::start(input, &spec), (None, None)));
        let line: Value = serde_json::from_str(&said.try_recv().unwrap()).unwrap();
        let parts = &line["message"]["content"];
        let kinds: Vec<_> = (0..5).map(|n| parts[n]["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["text", "text", "image", "text", "document"]);
        assert_eq!(parts[0]["text"], "Read this.");
        assert_eq!(parts[3]["text"], "b.pdf:");
        assert_eq!(parts[2]["source"]["data"], "YWJj");
        // The way in is closed after it.
        assert!(said.try_recv().is_err());
    }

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
