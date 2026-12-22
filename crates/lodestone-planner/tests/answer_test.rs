//! The example plans, and the schemas given to Claude Code.

use lodestone_domain::JobSize;
use lodestone_planner::answer::{
    questions_schema, read_questions, read_roadmap, read_size, roadmap_schema, size_schema,
};
use serde_json::{json, Value};

const GOOD: &str = include_str!("../examples/plans/good.json");
const BROKEN: &str = include_str!("../examples/plans/broken.json");

#[test]
fn the_good_example_is_accepted_whole() {
    let roadmap = read_roadmap(GOOD, JobSize::Large).unwrap();
    // Nothing is lost on the way in.
    let original: Value = serde_json::from_str(GOOD).unwrap();
    assert_eq!(serde_json::to_value(&roadmap).unwrap(), original);
}

#[test]
fn the_broken_example_gets_every_reason_at_once() {
    let rejected = read_roadmap(BROKEN, JobSize::Large).unwrap_err();
    assert_eq!(
        rejected.reasons,
        [
            "Task T2 may edit the whole project (\"**\"); name the folders or files it needs.",
            "Task T3 has no acceptance criteria.",
            "Task T4 has no scope.",
            "Task T5 has the path \"../web-app/src/report.ts\"; paths are relative to the project, with \"/\" and without \"..\".",
            "Milestone 2 says 200000 tokens, but its tasks add up to 210000.",
            "Task T5 depends on T8, which is not in the plan.",
            "These tasks wait for each other: T1 -> T3 -> T1.",
            "The plan says 580000 tokens, but its milestones add up to 570000.",
        ]
    );
}

#[test]
fn a_wrong_shape_is_explained() {
    let reason = |json: Value| read_size(&json.to_string()).unwrap_err().reasons.join("");
    let answer = |size: &str| {
        json!({"size": size, "reasons": ["r"], "tags": [],
            "token_estimates": {"small": 1, "medium": 2, "large": 3}})
    };

    assert!(read_size(&answer("small").to_string()).is_ok());
    assert!(reason(answer("huge")).contains("unknown variant `huge`"));
    assert!(reason(json!({"size": "small"})).contains("missing field `reasons`"));
    let mut extra = answer("small");
    extra["note"] = json!("hi");
    assert!(reason(extra).contains("unknown field `note`"));
    assert_eq!(
        read_questions("Sure! Here is").unwrap_err().reasons.len(),
        1
    );
}

#[test]
fn size_and_questions_are_checked_too() {
    let size = json!({"size": "small", "reasons": [], "tags": [],
        "token_estimates": {"small": 1, "medium": 2, "large": 3}});
    assert_eq!(
        read_size(&size.to_string()).unwrap_err().reasons,
        ["The size has no reasons."]
    );
    let questions = json!({"questions": [
        {"question": "Which?", "options": ["A", "B"], "default_option": "C"}]});
    assert_eq!(
        read_questions(&questions.to_string()).unwrap_err().reasons,
        ["Question 1 has the default \"C\", which is not one of its options."]
    );
}

/// Calls `visit` on every object in a JSON value.
fn each_object(value: &Value, visit: &mut impl FnMut(&serde_json::Map<String, Value>)) {
    match value {
        Value::Object(map) => {
            visit(map);
            map.values().for_each(|v| each_object(v, visit));
        }
        Value::Array(list) => list.iter().for_each(|v| each_object(v, visit)),
        _ => {}
    }
}

#[test]
fn schemas_are_closed_complete_and_plain() {
    for text in [size_schema(), questions_schema(), roadmap_schema()] {
        let schema: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(schema["type"], "object");
        each_object(&schema, &mut |map| {
            // `format: int64` is not a standard format: strict validators refuse it.
            assert!(!map.contains_key("format"), "{map:?}");
            assert!(!map.contains_key("$ref"), "{map:?}");
            if let Some(Value::Object(fields)) = map.get("properties") {
                assert_eq!(map["additionalProperties"], false);
                assert_eq!(map["required"].as_array().unwrap().len(), fields.len());
                for (name, field) in fields {
                    assert!(field["description"].is_string(), "{name} is not described");
                }
            }
        });
    }
}

#[test]
fn the_roadmap_schema_names_the_fields_of_a_task() {
    let schema: Value = serde_json::from_str(&roadmap_schema()).unwrap();
    let task = &schema["properties"]["milestones"]["items"]["properties"]["tasks"]["items"];
    let example: Value = serde_json::from_str(GOOD).unwrap();
    let in_example = example["milestones"][0]["tasks"][0].as_object().unwrap();
    let in_schema = task["properties"].as_object().unwrap();
    assert!(in_example.keys().all(|k| in_schema.contains_key(k)));
    assert_eq!(in_schema.len(), in_example.len());
    assert_eq!(in_schema["token_estimate"]["type"], "integer");
}
