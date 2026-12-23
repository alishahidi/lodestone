//! What becomes of one file: what the library wants, what Lodestone wrote there last, and what stands
//! there now. Whatever Lodestone did not write itself stays, unless the user says otherwise.

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::files::Content;
use crate::form::plain;
use crate::json::JsonFile;
use crate::part::{has_mark, Parted};

/// What applying the library does to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    /// It says what the library says.
    Same,
    /// It is not there yet.
    New,
    /// The project has the file. Lodestone's part comes into it.
    Merged,
    /// Lodestone wrote it, and the library changed.
    Updated,
    /// Lodestone wrote it, and the library does not have it any more.
    Removed,
    /// Lodestone wrote it, and somebody changed it since. It stays so.
    ByHand,
    /// The project has something else there. It stays.
    Yours,
    /// Lodestone cannot use it. It stays.
    Refused,
}

impl FileState {
    /// Whether the user must say that the library wins.
    pub fn is_kept(self) -> bool {
        matches!(self, Self::ByHand | Self::Yours)
    }
}

/// A file after the library is applied.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Merge {
    pub(crate) state: FileState,
    /// Its text then. `None` when it is not there.
    pub(crate) after: Option<String>,
    /// What of it is Lodestone's then.
    pub(crate) known: Option<Content>,
}

/// Merges one file. `disk` is its text, `known` what Lodestone wrote there last, `wanted` what the library
/// says. With `replace` the library wins over what somebody else wrote in Lodestone's place.
pub(crate) fn merge(
    disk: Option<&str>,
    known: Option<&Content>,
    wanted: Option<&Content>,
    replace: bool,
) -> Result<Merge, String> {
    match wanted.or(known) {
        None => Ok(Merge {
            state: FileState::Same,
            after: disk.map(str::to_owned),
            known: None,
        }),
        Some(Content::Whole(_)) => {
            let place = Place {
                now: disk,
                known: text(known),
                wanted: text(wanted),
            };
            let (state, now) = place.decide(replace);
            Ok(Merge {
                state,
                after: match now {
                    Now::Stays => disk.map(str::to_owned),
                    Now::Is(new) => new.map(str::to_owned),
                },
                known: place.known_after(state, replace).map(Content::Whole),
            })
        }
        Some(Content::Part(_)) => merge_part(disk, known, wanted, replace),
        Some(Content::Values(_)) => merge_values(disk, known, wanted, replace),
    }
}

fn text(content: Option<&Content>) -> Option<&str> {
    match content {
        Some(Content::Whole(text) | Content::Part(text)) => Some(text),
        _ => None,
    }
}

/// A text that is Lodestone's as a whole.
struct Place<'a> {
    now: Option<&'a str>,
    known: Option<&'a str>,
    wanted: Option<&'a str>,
}

/// What a text becomes.
enum Now<'a> {
    Stays,
    Is(Option<&'a str>),
}

impl<'a> Place<'a> {
    fn decide(&self, replace: bool) -> (FileState, Now<'a>) {
        let same = |a: Option<&str>, b: Option<&str>| a.map(plain) == b.map(plain);
        // The ends of lines count only when the library changed them, such as in a script that did not start.
        let repairs = self.now.is_some() && self.now == self.known && self.known != self.wanted;
        if same(self.now, self.wanted) && !repairs {
            return (FileState::Same, Now::Stays);
        }
        let state = match (self.now, self.known) {
            (None, None) => FileState::New,
            (Some(_), None) => FileState::Yours,
            (now, known) if !same(now, known) => FileState::ByHand,
            _ if self.wanted.is_none() => FileState::Removed,
            _ => FileState::Updated,
        };
        if state.is_kept() && !replace {
            return (state, Now::Stays);
        }
        (state, Now::Is(self.wanted))
    }

    /// What Lodestone knows to be its own afterwards.
    fn known_after(&self, state: FileState, replace: bool) -> Option<String> {
        let known = match state.is_kept() && !replace {
            // What somebody changed and the library does not have any more is theirs from now on.
            true => self.known.filter(|_| self.wanted.is_some()),
            false => self.wanted,
        };
        known.map(str::to_owned)
    }
}

fn merge_part(
    disk: Option<&str>,
    known: Option<&Content>,
    wanted: Option<&Content>,
    replace: bool,
) -> Result<Merge, String> {
    if text(wanted).is_some_and(has_mark) {
        return Err("Its text has a line that begins with <!-- lodestone:begin or <!-- lodestone:end. Lodestone uses these itself.".into());
    }
    let parted = Parted::new(disk.unwrap_or_default())?;
    let place = Place {
        now: parted.part,
        known: text(known),
        wanted: text(wanted),
    };
    let (state, now) = place.decide(replace);
    // The comments say that it is Lodestone's, also when it was written on another computer.
    let state = match state {
        FileState::Yours => FileState::ByHand,
        FileState::New if disk.is_some() => FileState::Merged,
        other => other,
    };
    Ok(Merge {
        state,
        after: match now {
            Now::Stays => disk.map(str::to_owned),
            Now::Is(part) => parted.with(part),
        },
        known: place.known_after(state, replace).map(Content::Part),
    })
}

/// One value of Lodestone in a JSON file: a hook in the list of its event, or a server under its name.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    section: String,
    name: String,
    value: Value,
    /// Whether it stands in a list under that name, with others.
    in_list: bool,
}

impl Entry {
    fn is_at(&self, other: &Self) -> bool {
        (&self.section, &self.name) == (&other.section, &other.name)
    }

    /// Whether this is probably the other one after somebody changed it.
    fn is_like(&self, other: &Self) -> bool {
        self.is_at(other) && (!self.in_list || share_a_command(&self.value, &other.value))
    }
}

fn share_a_command(one: &Value, other: &Value) -> bool {
    let commands = |group: &Value| -> Vec<String> {
        let hooks = group["hooks"].as_array().cloned().unwrap_or_default();
        let command = |h: &Value| h["command"].as_str().map(str::to_owned);
        hooks.iter().filter_map(command).collect()
    };
    let other = commands(other);
    commands(one).iter().any(|c| other.contains(c))
}

/// Every value in the sections that Lodestone writes, one by one.
fn entries(file: &Value, sections: &[String]) -> Result<Vec<Entry>, String> {
    let mut found = Vec::new();
    for section in sections {
        let Some(names) = file.get(section) else {
            continue;
        };
        let Value::Object(names) = names else {
            return Err(format!("\"{section}\" in it is not an object."));
        };
        for (name, value) in names {
            let entry = |value: &Value, in_list| Entry {
                section: section.clone(),
                name: name.clone(),
                value: value.clone(),
                in_list,
            };
            match (section.as_str(), value) {
                ("hooks", Value::Array(list)) => {
                    found.extend(list.iter().map(|value| entry(value, true)));
                }
                ("hooks", _) => return Err(format!("The hooks of {name} in it are not a list.")),
                _ => found.push(entry(value, false)),
            }
        }
    }
    Ok(found)
}

fn values(content: Option<&Content>) -> Value {
    match content {
        Some(Content::Values(values)) => values.clone(),
        _ => json!({}),
    }
}

fn merge_values(
    disk: Option<&str>,
    known: Option<&Content>,
    wanted: Option<&Content>,
    replace: bool,
) -> Result<Merge, String> {
    let (known, wanted) = (values(known), values(wanted));
    let mut sections: Vec<String> = Vec::new();
    for values in [&known, &wanted].into_iter().filter_map(Value::as_object) {
        sections.extend(values.keys().cloned());
    }
    sections.sort();
    sections.dedup();
    let known = entries(&known, &sections)?;
    let wanted = entries(&wanted, &sections)?;
    let blank = disk.is_none_or(|text| text.trim().is_empty());
    let text = if blank { "{}" } else { disk.unwrap_or("{}") };
    let file = JsonFile::new(text).map_err(|e| format!("It is not JSON that can be read: {e}."))?;
    let mut work = ValueMerge {
        theirs: entries(&file.value(), &sections)?,
        file,
        replace,
        kept: None,
        ours: Vec::new(),
    };
    work.take_out(&known, &wanted)?;
    for entry in &wanted {
        work.put_in(entry, &known)?;
    }
    let ValueMerge {
        file, kept, ours, ..
    } = work;
    let changed = file.text() != text;
    let state = match kept {
        Some(state) => state,
        None if !changed => FileState::Same,
        None if blank => FileState::New,
        None if known.is_empty() => FileState::Merged,
        None if wanted.is_empty() => FileState::Removed,
        None => FileState::Updated,
    };
    let after = match changed {
        false => disk.map(str::to_owned),
        true if file.value() == json!({}) => None,
        true if blank => Some(format!("{}\n", file.text())),
        true => Some(file.text().to_owned()),
    };
    Ok(Merge {
        state,
        after,
        known: together(ours).map(Content::Values),
    })
}

/// The merge of a JSON file while it goes on.
struct ValueMerge {
    file: JsonFile,
    /// What stands in the file now.
    theirs: Vec<Entry>,
    replace: bool,
    /// Set when something of somebody else is in the way.
    kept: Option<FileState>,
    /// What is Lodestone's afterwards.
    ours: Vec<Entry>,
}

impl ValueMerge {
    /// Takes out what the library does not have any more. What it only changed is replaced.
    fn take_out(&mut self, known: &[Entry], wanted: &[Entry]) -> Result<(), String> {
        for old in known.iter().filter(|k| !wanted.contains(k)) {
            let new = wanted
                .iter()
                .find(|w| w.is_like(old) && !self.theirs.contains(w));
            if self.theirs.contains(old) {
                match new {
                    Some(new) => self.exchange(old, new)?,
                    None => self.remove(old)?,
                }
                continue;
            }
            let changed = |t: &&Entry| t.is_like(old) && !wanted.contains(t) && !known.contains(t);
            let theirs = self.theirs.iter().find(changed).cloned();
            // Without a successor in the library nobody else looks at it.
            if let (Some(theirs), false) = (theirs, wanted.iter().any(|w| w.is_like(old))) {
                self.kept = Some(FileState::ByHand);
                if self.replace {
                    self.remove(&theirs)?;
                    self.leave_others(&theirs, old)?;
                }
            }
        }
        Ok(())
    }

    fn put_in(&mut self, new: &Entry, known: &[Entry]) -> Result<(), String> {
        if self.theirs.contains(new) {
            self.ours.push(new.clone());
            return Ok(());
        }
        let in_the_way = |t: &&Entry| t.is_like(new) && !self.ours.contains(t);
        let theirs = self.theirs.iter().find(in_the_way).cloned();
        let was_there = known.iter().any(|k| k == new || k.is_like(new));
        if theirs.is_none() && !known.contains(new) {
            self.ours.push(new.clone());
            return self.add(new);
        }
        self.kept = Some(match was_there {
            true => FileState::ByHand,
            false => self.kept.unwrap_or(FileState::Yours),
        });
        if self.replace {
            self.ours.push(new.clone());
            return match theirs {
                Some(theirs) => {
                    self.exchange(&theirs, new)?;
                    self.leave_others(&theirs, new)
                }
                None => self.add(new),
            };
        }
        // Somebody took it out. It must not come back by itself the next time.
        self.ours.extend(known.iter().find(|k| *k == new).cloned());
        Ok(())
    }

    fn add(&mut self, new: &Entry) -> Result<(), String> {
        let (section, name) = (new.section.as_str(), new.name.as_str());
        if self.file.place_of(&[], section)?.is_none() {
            self.file.add(&[], Some(section), &json!({}))?;
        }
        if !new.in_list {
            self.file.add(&[section], Some(name), &new.value)?;
        } else if self.file.place_of(&[section], name)?.is_none() {
            self.file.add(&[section], Some(name), &json!([new.value]))?;
        } else {
            self.file.add(&[section, name], None, &new.value)?;
        }
        self.theirs.push(new.clone());
        Ok(())
    }

    /// Puts back the hooks that stood in one group with the one that was replaced. They are somebody else's.
    fn leave_others(&mut self, theirs: &Entry, ours: &Entry) -> Result<(), String> {
        if !theirs.in_list {
            return Ok(());
        }
        let mut group = theirs.clone();
        let is_ours = |hook: &Value| share_a_command(&json!({ "hooks": [hook] }), &ours.value);
        if let Some(hooks) = group.value["hooks"].as_array_mut() {
            hooks.retain(|hook| !is_ours(hook));
            if !hooks.is_empty() {
                return self.add(&group);
            }
        }
        Ok(())
    }

    fn exchange(&mut self, old: &Entry, new: &Entry) -> Result<(), String> {
        let Some((path, place)) = self.find(old)? else {
            return Ok(());
        };
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        self.file.replace(&path, place, &new.value)?;
        if let Some(there) = self.theirs.iter_mut().find(|t| *t == old) {
            *there = new.clone();
        }
        Ok(())
    }

    /// Takes a value out, and what is empty without it.
    fn remove(&mut self, old: &Entry) -> Result<(), String> {
        let Some((path, place)) = self.find(old)? else {
            return Ok(());
        };
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        self.file.remove(&path, place)?;
        for depth in (1..=path.len()).rev() {
            let pointer: String = path[..depth].iter().map(|n| format!("/{n}")).collect();
            let value = self.file.value();
            let left = value.pointer(&pointer);
            if left.is_some_and(|v| *v == json!({}) || *v == json!([])) {
                let above = &path[..depth - 1];
                if let Some(place) = self.file.place_of(above, path[depth - 1])? {
                    self.file.remove(above, place)?;
                }
            }
        }
        if let Some(there) = self.theirs.iter().position(|t| t == old) {
            self.theirs.remove(there);
        }
        Ok(())
    }

    /// The object or list that a value stands in, and its place there.
    fn find(&self, entry: &Entry) -> Result<Option<(Vec<String>, usize)>, String> {
        if !entry.in_list {
            let place = self.file.place_of(&[&entry.section], &entry.name)?;
            return Ok(place.map(|place| (vec![entry.section.clone()], place)));
        }
        let file = self.file.value();
        let list = file[&entry.section][&entry.name].as_array();
        let place = list.and_then(|list| list.iter().position(|v| *v == entry.value));
        let path = vec![entry.section.clone(), entry.name.clone()];
        Ok(place.map(|place| (path, place)))
    }
}

/// The entries as the values of a file. `None` for none.
fn together(entries: Vec<Entry>) -> Option<Value> {
    if entries.is_empty() {
        return None;
    }
    let mut sections = Map::new();
    for entry in entries {
        let names = sections.entry(entry.section).or_insert_with(|| json!({}));
        match entry.in_list {
            false => names[&entry.name] = entry.value,
            true => match names[&entry.name].as_array_mut() {
                Some(list) => list.push(entry.value),
                None => names[&entry.name] = json!([entry.value]),
            },
        }
    }
    Some(Value::Object(sections))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(text: &str) -> Content {
        Content::Whole(text.into())
    }

    fn hooks(list: &[(&str, &str, u32)]) -> Content {
        let mut events = json!({});
        for (event, command, timeout) in list {
            let hook = json!({ "type": "command", "command": command, "timeout": timeout });
            let group = json!({ "hooks": [hook] });
            match events[event].as_array_mut() {
                Some(list) => list.push(group),
                None => events[event] = json!([group]),
            }
        }
        Content::Values(json!({ "hooks": events }))
    }

    fn servers(list: &[(&str, &str)]) -> Content {
        let named = list
            .iter()
            .map(|(n, c)| ((*n).into(), json!({ "command": c })));
        Content::Values(json!({ "mcpServers": named.collect::<Map<_, _>>() }))
    }

    fn json_of(merge: &Merge) -> Value {
        serde_json::from_str(merge.after.as_deref().expect("a file")).expect("JSON")
    }

    #[test]
    fn a_whole_file_is_decided_by_who_wrote_it() {
        use FileState::*;
        let (old, new) = (whole("old\n"), whole("new\n"));
        // now, known, wanted: the state, and the text without and with "replace".
        let cases = [
            (None, None, Some(&new), New, Some("new\n"), Some("new\n")),
            (
                Some("new\r\n"),
                None,
                Some(&new),
                Same,
                Some("new\r\n"),
                Some("new\r\n"),
            ),
            (
                Some("mine\n"),
                None,
                Some(&new),
                Yours,
                Some("mine\n"),
                Some("new\n"),
            ),
            (
                Some("old\n"),
                Some(&old),
                Some(&new),
                Updated,
                Some("new\n"),
                Some("new\n"),
            ),
            (
                Some("mine\n"),
                Some(&old),
                Some(&new),
                ByHand,
                Some("mine\n"),
                Some("new\n"),
            ),
            (
                Some("mine\n"),
                Some(&new),
                Some(&new),
                ByHand,
                Some("mine\n"),
                Some("new\n"),
            ),
            (None, Some(&new), Some(&new), ByHand, None, Some("new\n")),
            (Some("old\n"), Some(&old), None, Removed, None, None),
            (
                Some("mine\n"),
                Some(&old),
                None,
                ByHand,
                Some("mine\n"),
                None,
            ),
            (None, Some(&old), None, Same, None, None),
        ];
        for (now, known, wanted, state, stays, replaced) in cases {
            let case = format!("{now:?} {known:?} {wanted:?}");
            for (replace, after) in [(false, stays), (true, replaced)] {
                let merged = merge(now, known, wanted, replace).unwrap();
                assert_eq!(
                    (merged.state, merged.after.as_deref()),
                    (state, after),
                    "{case}"
                );
                let ours = match state.is_kept() && !replace {
                    true => known.filter(|_| wanted.is_some()),
                    false => wanted,
                };
                assert_eq!(merged.known.as_ref(), ours, "{case}");
            }
        }
    }

    #[test]
    fn a_part_is_merged_and_changes_in_it_are_noticed() {
        let part = Content::Part("Be kind.\n".into());
        let first = merge(Some("# Mine\n"), None, Some(&part), false).unwrap();
        assert_eq!(first.state, FileState::Merged);
        let text = first.after.unwrap();
        assert!(text.starts_with("# Mine\n\n<!--"));

        // The project's own lines may change.
        let own = text.replace("# Mine", "# Mine\n- More");
        let same = merge(Some(&own), Some(&part), Some(&part), false).unwrap();
        assert_eq!(same.state, FileState::Same);
        // Those of Lodestone too, but it is noticed.
        let changed = text.replace("Be kind.", "Be kind.\nBe quick.");
        for known in [Some(&part), None] {
            let kept = merge(Some(&changed), known, Some(&part), false).unwrap();
            assert_eq!(kept.state, FileState::ByHand);
            assert_eq!(kept.after.as_deref(), Some(changed.as_str()));
            let back = merge(Some(&changed), known, Some(&part), true).unwrap();
            assert_eq!(back.after.as_deref(), Some(text.as_str()));
        }
        let gone = merge(Some(&text), Some(&part), None, false).unwrap();
        assert_eq!(gone.state, FileState::Removed);
        assert_eq!(gone.after.as_deref(), Some("# Mine\n"));
        let mark = Content::Part("<!-- lodestone:end -->\n".into());
        assert!(merge(None, None, Some(&mark), false).is_err());
    }

    #[test]
    fn the_users_own_hooks_stay() {
        let own = "{\n  \"permissions\": { \"deny\": [\"Bash(rm -rf *)\"] },\n  \"hooks\": {\n    \"Stop\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mine\" }] }]\n  }\n}\n";
        let first = hooks(&[("Stop", "make test", 120), ("PreToolUse", "guard", 5)]);
        let applied = merge(Some(own), None, Some(&first), false).unwrap();
        assert_eq!(applied.state, FileState::Merged);
        assert_eq!(applied.known.as_ref(), Some(&first));
        let text = applied.after.clone().unwrap();
        assert!(text.contains("\"deny\": [\"Bash(rm -rf *)\"]"), "{text}");
        let stop = &json_of(&applied)["hooks"]["Stop"];
        assert_eq!(stop.as_array().unwrap().len(), 2);
        let again = merge(Some(&text), Some(&first), Some(&first), false).unwrap();
        assert_eq!(again.state, FileState::Same);

        // The library changes one and drops the other.
        let second = hooks(&[("Stop", "make test", 300)]);
        let updated = merge(Some(&text), Some(&first), Some(&second), false).unwrap();
        assert_eq!(updated.state, FileState::Updated);
        let now = json_of(&updated);
        assert_eq!(now["hooks"]["Stop"][1]["hooks"][0]["timeout"], 300);
        assert!(now["hooks"].get("PreToolUse").is_none());

        // Without the library everything is as it was.
        let gone = merge(Some(&text), Some(&first), None, false).unwrap();
        assert_eq!(gone.state, FileState::Removed);
        assert_eq!(gone.after.as_deref(), Some(own));
    }

    #[test]
    fn a_hook_changed_by_hand_is_kept_or_put_back_but_never_doubled() {
        let ours = hooks(&[("Stop", "make test", 120)]);
        let text = merge(None, None, Some(&ours), false)
            .unwrap()
            .after
            .unwrap();
        let theirs = text.replace("120", "300");
        let newer = hooks(&[("Stop", "make test", 60)]);
        for wanted in [&ours, &newer] {
            let kept = merge(Some(&theirs), Some(&ours), Some(wanted), false).unwrap();
            assert_eq!(kept.state, FileState::ByHand);
            assert_eq!(kept.after.as_deref(), Some(theirs.as_str()));
            let back = merge(Some(&theirs), Some(&ours), Some(wanted), true).unwrap();
            assert_eq!(json_of(&back), values(Some(wanted)));
            assert_eq!(back.known.as_ref(), Some(wanted));
        }
        // The library does not have it any more.
        let kept = merge(Some(&theirs), Some(&ours), None, false).unwrap();
        assert_eq!((kept.state, kept.known), (FileState::ByHand, None));
        let gone = merge(Some(&theirs), Some(&ours), None, true).unwrap();
        assert_eq!(gone.after, None);

        // Taken out by hand: it does not come back, also not the second time.
        let kept = merge(Some("{}"), Some(&ours), Some(&ours), false).unwrap();
        assert_eq!(kept.state, FileState::ByHand);
        assert_eq!(kept.after.as_deref(), Some("{}"));
        assert_eq!(kept.known.as_ref(), Some(&ours));
        let back = merge(Some("{}"), Some(&ours), Some(&ours), true).unwrap();
        assert_eq!(json_of(&back), values(Some(&ours)));
    }

    #[test]
    fn two_hooks_with_one_command_do_not_stand_in_each_others_way() {
        let one = hooks(&[("Stop", "make test", 120)]);
        let two = hooks(&[("Stop", "make test", 120), ("Stop", "make test", 60)]);
        let text = merge(None, None, Some(&one), false).unwrap().after.unwrap();
        let both = merge(Some(&text), Some(&one), Some(&two), false).unwrap();
        assert_eq!(both.state, FileState::Updated);
        assert_eq!(json_of(&both), values(Some(&two)));
        let back = merge(both.after.as_deref(), Some(&two), Some(&one), false).unwrap();
        assert_eq!(json_of(&back), values(Some(&one)));
    }

    #[test]
    fn a_server_of_the_user_with_the_same_name_stays() {
        let own = "{ \"mcpServers\": { \"db\": { \"command\": \"mine\" } } }";
        let wanted = servers(&[("db", "ours"), ("tickets", "t")]);
        let kept = merge(Some(own), None, Some(&wanted), false).unwrap();
        assert_eq!(kept.state, FileState::Yours);
        // The other one comes in all the same.
        let now = json_of(&kept);
        assert_eq!(now["mcpServers"]["db"]["command"], "mine");
        assert_eq!(now["mcpServers"]["tickets"]["command"], "t");
        assert_eq!(kept.known, Some(servers(&[("tickets", "t")])));
        let ours = merge(Some(own), None, Some(&wanted), true).unwrap();
        assert_eq!(json_of(&ours), values(Some(&wanted)));

        // What Lodestone wrote itself is updated.
        let newer = servers(&[("tickets", "t2")]);
        let text = kept.after.unwrap();
        let updated = merge(Some(&text), kept.known.as_ref(), Some(&newer), false).unwrap();
        assert_eq!(updated.state, FileState::Updated);
        assert_eq!(json_of(&updated)["mcpServers"]["tickets"]["command"], "t2");
        assert_eq!(json_of(&updated)["mcpServers"]["db"]["command"], "mine");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_refused() {
        let ours = hooks(&[("Stop", "make test", 120)]);
        for text in [
            "{ // mine\n}",
            "[]",
            "{\"hooks\": []}",
            "{\"hooks\": {\"Stop\": {}}}",
        ] {
            assert!(
                merge(Some(text), None, Some(&ours), true).is_err(),
                "{text}"
            );
        }
        let made = merge(Some("\n"), None, Some(&ours), false).unwrap();
        assert_eq!(made.state, FileState::New);
        assert!(made.after.unwrap().ends_with("}\n"));
    }
}
