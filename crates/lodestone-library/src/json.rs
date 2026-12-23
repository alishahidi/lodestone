//! Changes one value in a JSON file and leaves every other character as the user wrote it.

use std::fmt;
use std::ops::Range;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::value::RawValue;
use serde_json::Value;

type Result<T> = std::result::Result<T, String>;

/// A JSON file whose outermost value is an object.
#[derive(Debug, Clone)]
pub(crate) struct JsonFile {
    text: String,
}

/// An object or a list in the text.
struct Holder {
    /// Where it stands, with its brackets.
    at: Range<usize>,
    /// Its values, with their names in an object.
    values: Vec<(Option<String>, Range<usize>)>,
}

impl JsonFile {
    /// Reads a file. The error says what is wrong with it.
    pub(crate) fn new(text: &str) -> Result<Self> {
        let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if !value.is_object() {
            return Err("it holds no object".into());
        }
        Ok(Self {
            text: text.to_owned(),
        })
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The whole file as a value.
    pub(crate) fn value(&self) -> Value {
        // It was read before, and every change is tested to keep it JSON.
        serde_json::from_str(&self.text).unwrap_or_default()
    }

    /// Puts a value at the end of the object or list at `path`. `name` is for an object.
    pub(crate) fn add(&mut self, path: &[&str], name: Option<&str>, value: &Value) -> Result<()> {
        let holder = self.holder(path)?;
        let unit = self.indent();
        let end = line_end(&self.text);
        // A file on one line stays on one line.
        let is_flat = !self.text.trim().contains('\n') && self.text.trim() != "{}";
        let lines = |depth: usize| match is_flat {
            true => String::new(),
            false => format!("{end}{}", unit.repeat(depth)),
        };
        let inner = lines(path.len() + 1);
        let written = match is_flat {
            true => value.to_string(),
            false => pretty(value, &unit).replace('\n', &inner),
        };
        let named = name.map_or(String::new(), |n| format!("{}: ", Value::from(n)));
        match holder.values.last() {
            Some((_, last)) => {
                let new = format!(",{inner}{named}{written}");
                self.text.insert_str(last.end, &new);
            }
            None => {
                let new = format!("{inner}{named}{written}{}", lines(path.len()));
                let inside = holder.at.start + 1..holder.at.end - 1;
                self.text.replace_range(inside, &new);
            }
        }
        Ok(())
    }

    /// Takes the value with this place out of the object or list at `path`.
    pub(crate) fn remove(&mut self, path: &[&str], place: usize) -> Result<()> {
        let holder = self.holder(path)?;
        let Some((_, value)) = holder.values.get(place) else {
            return Ok(());
        };
        let gone = match place.checked_sub(1).and_then(|n| holder.values.get(n)) {
            Some((_, before)) => before.end..value.end,
            None if holder.values.len() == 1 => holder.at.start + 1..holder.at.end - 1,
            None => {
                let comma = self.text[value.end..].find(',').unwrap_or_default();
                holder.at.start + 1..value.end + comma + 1
            }
        };
        self.text.replace_range(gone, "");
        Ok(())
    }

    /// Writes another value to this place of the object or list at `path`.
    pub(crate) fn replace(&mut self, path: &[&str], place: usize, value: &Value) -> Result<()> {
        let holder = self.holder(path)?;
        let Some((_, old)) = holder.values.get(place) else {
            return Ok(());
        };
        let start = self.text[..old.start]
            .rfind('\n')
            .map_or(old.start, |n| n + 1);
        let line = &self.text[start..old.start];
        let indent = &line[..line.len() - line.trim_start().len()];
        let is_long = self.text[old.clone()].contains('\n');
        let new = match is_long {
            true => {
                let end = line_end(&self.text);
                pretty(value, &self.indent()).replace('\n', &format!("{end}{indent}"))
            }
            false => value.to_string(),
        };
        self.text.replace_range(old.clone(), &new);
        Ok(())
    }

    /// The place of a name in the object at `path`. JavaScript takes the last one of the same name.
    pub(crate) fn place_of(&self, path: &[&str], name: &str) -> Result<Option<usize>> {
        let holder = self.holder(path)?;
        let is_it = |(n, _): &(Option<String>, _)| n.as_deref() == Some(name);
        Ok(holder.values.iter().rposition(is_it))
    }

    /// The object or list that is found by these names.
    fn holder(&self, path: &[&str]) -> Result<Holder> {
        let start = self.text.len() - self.text.trim_start().len();
        let mut holder = self.read(start..self.text.trim_end().len())?;
        for name in path {
            let found = holder
                .values
                .iter()
                .rfind(|(n, _)| n.as_deref() == Some(*name));
            let Some((_, at)) = found else {
                return Err(format!("it has no \"{name}\""));
            };
            holder = self.read(at.clone())?;
        }
        Ok(holder)
    }

    fn read(&self, at: Range<usize>) -> Result<Holder> {
        let text = &self.text[at.clone()];
        let parts: Parts = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let place = |raw: &str| {
            let start = at.start + (raw.as_ptr() as usize - text.as_ptr() as usize);
            start..start + raw.len()
        };
        let values = parts.0.into_iter();
        Ok(Holder {
            values: values.map(|(name, raw)| (name, place(raw))).collect(),
            at,
        })
    }

    /// What one level is moved in by.
    fn indent(&self) -> String {
        let mut lines = self.text.lines().skip(1);
        let first = lines.find(|l| l.trim_start().starts_with('"'));
        let space = first.map(|l| &l[..l.len() - l.trim_start().len()]);
        space.filter(|s| !s.is_empty()).unwrap_or("  ").to_owned()
    }
}

/// How the lines of a text end.
pub(crate) fn line_end(text: &str) -> &'static str {
    match text.contains("\r\n") {
        true => "\r\n",
        false => "\n",
    }
}

/// The text of a value on several lines, without spaces before the first and with `\n` between them.
fn pretty(value: &Value, indent: &str) -> String {
    let mut out = Vec::new();
    let form = PrettyFormatter::with_indent(indent.as_bytes());
    // Writing a value to memory cannot fail.
    let _ = value.serialize(&mut Serializer::with_formatter(&mut out, form));
    String::from_utf8_lossy(&out).into_owned()
}

/// The values of an object or a list, as they stand in the text.
struct Parts<'a>(Vec<(Option<String>, &'a str)>);

impl<'de> Deserialize<'de> for Parts<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Each;
        impl<'de> Visitor<'de> for Each {
            type Value = Parts<'de>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object or a list")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut parts = Vec::new();
                while let Some((name, raw)) = map.next_entry::<String, &'de RawValue>()? {
                    parts.push((Some(name), raw.get()));
                }
                Ok(Parts(parts))
            }

            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut list: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut parts = Vec::new();
                while let Some(raw) = list.next_element::<&'de RawValue>()? {
                    parts.push((None, raw.get()));
                }
                Ok(Parts(parts))
            }
        }
        deserializer.deserialize_any(Each)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const OWN: &str = "{\n    \"z\": [\"Bash(rm -rf *)\"],  \n    \"hooks\": {\n        \"Stop\": [ {\"a\": 1.0} ]\n    },\n    \"a\": {}\n}\n";

    #[test]
    fn a_value_is_added_and_the_rest_stays() {
        let mut file = JsonFile::new(OWN).unwrap();
        file.add(&["hooks", "Stop"], None, &json!({ "b": [2] }))
            .unwrap();
        let expected = OWN.replace(
            "{\"a\": 1.0}",
            "{\"a\": 1.0},\n            {\n                \"b\": [\n                    2\n                ]\n            }",
        );
        assert_eq!(file.text(), expected);
        file.remove(&["hooks", "Stop"], 1).unwrap();
        assert_eq!(file.text(), OWN);

        file.add(&["a"], Some("x \"y\""), &json!(1)).unwrap();
        assert_eq!(file.value()["a"], json!({ "x \"y\"": 1 }));
        assert!(file
            .text()
            .contains("\"a\": {\n        \"x \\\"y\\\"\": 1\n    }"));
    }

    #[test]
    fn every_value_can_be_taken_out_and_replaced() {
        let all = json!({ "a": [1, 2, 3], "b": { "c": "," }, "d": "]" });
        for text in [all.to_string(), pretty(&all, "\t")] {
            for place in 0..3 {
                let mut file = JsonFile::new(&text).unwrap();
                file.remove(&["a"], place).unwrap();
                file.remove(&[], 1).unwrap();
                let mut left = vec![1, 2, 3];
                left.remove(place);
                assert_eq!(file.value(), json!({ "a": left, "d": "]" }));
                file.replace(&["a"], 1, &json!({ "e": [1] })).unwrap();
                assert_eq!(file.value()["a"][1], json!({ "e": [1] }));
            }
            let mut file = JsonFile::new(&text).unwrap();
            for _ in 0..3 {
                file.remove(&[], 0).unwrap();
            }
            assert_eq!(file.text(), "{}");
        }
    }

    #[test]
    fn an_empty_file_gets_lines_and_a_short_one_stays_short() {
        let mut file = JsonFile::new("{}").unwrap();
        file.add(&[], Some("a"), &json!({ "b": 1 })).unwrap();
        assert_eq!(file.text(), "{\n  \"a\": {\n    \"b\": 1\n  }\n}");
        let mut file = JsonFile::new("{\"a\":1}\n").unwrap();
        file.add(&[], Some("b"), &json!([1])).unwrap();
        assert_eq!(file.text(), "{\"a\":1,\"b\": [1]}\n");
        let mut file = JsonFile::new("{\r\n  \"a\": 1\r\n}").unwrap();
        file.add(&[], Some("b"), &json!([1])).unwrap();
        assert_eq!(
            file.text(),
            "{\r\n  \"a\": 1,\r\n  \"b\": [\r\n    1\r\n  ]\r\n}"
        );
    }

    #[test]
    fn a_name_that_stands_twice_means_the_last_one() {
        let mut file = JsonFile::new("{\"a\": [1], \"a\": [2]}").unwrap();
        file.add(&["a"], None, &json!(3)).unwrap();
        assert_eq!(file.value()["a"], json!([2, 3]));
        assert_eq!(file.place_of(&[], "a"), Ok(Some(1)));
    }

    #[test]
    fn what_is_no_object_is_refused() {
        for text in ["", "[1]", "{ // mine\n}", "{\"a\": 1,}"] {
            assert!(JsonFile::new(text).is_err(), "{text}");
        }
    }
}
