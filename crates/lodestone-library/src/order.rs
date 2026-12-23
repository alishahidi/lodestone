//! The files that Lodestone writes itself: which instruction wins, and where to look things up.
//! Claude Code has no setting for the first, and reads rules in the order of the disk (decision D57).

use lodestone_domain::InstructionSource;

/// A comment on a line of its own, which the model does not see.
const MADE_BY: &str = "<!-- Written by Lodestone from the library. Change it there. -->\n";

/// A rule as the order names it: its file and its priority.
pub(crate) type Ranked = (String, u8);

/// What a session reads about which instruction wins.
pub(crate) fn order_text(
    order: &[InstructionSource],
    mut whole: Vec<Ranked>,
    mut scoped: Vec<Ranked>,
) -> String {
    let mut text = format!(
        "{MADE_BY}# Which instruction wins\n\nWhen two instructions disagree, follow the one that \
         stands higher in this list:\n\n"
    );
    for (at, source) in order.iter().enumerate() {
        text.push_str(&format!("{}. {}\n", at + 1, describe(*source)));
    }
    let lists = [
        ("the rules without paths", &mut whole),
        ("the rules for certain paths", &mut scoped),
    ];
    for (which, rules) in lists {
        // One rule alone has nothing to disagree with.
        if rules.len() < 2 {
            continue;
        }
        rules.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        text.push_str(&format!(
            "\nWhen two of {which} disagree, the one with the higher number wins:\n\n"
        ));
        for (file, priority) in rules {
            text.push_str(&format!("- `{file}`: {priority}\n"));
        }
    }
    text
}

fn describe(source: InstructionSource) -> &'static str {
    match source {
        InstructionSource::Request => "What the user asks for.",
        InstructionSource::WorkspaceRules => {
            "Instructions for the whole project: the rules without paths, then `CLAUDE.md` and `AGENTS.md`."
        }
        InstructionSource::ScopedRules => "Rules for certain paths.",
        InstructionSource::ModuleConventions => {
            "How the files that you edit are written already."
        }
        InstructionSource::BestPractice => "What you would do on your own.",
        InstructionSource::Plugins => "What an installed plugin says.",
    }
}

/// What a session reads about the documents, templates and requests: their files and names. It opens
/// them when it needs them.
pub(crate) fn lookup_text(files: &[(String, String)]) -> String {
    let mut text = format!(
        "{MADE_BY}# Where to look things up\n\nRead one of these files when you need it:\n\n"
    );
    for (file, name) in files {
        text.push_str(&format!("- `{file}`: {name}\n"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use lodestone_domain::library::default_order;

    #[test]
    fn the_order_and_the_priorities_are_written_down() {
        let mut order = default_order();
        order.swap(1, 2);
        let rule = |file: &str, priority| (format!("{file}.md"), priority);
        let whole = vec![rule("tests", 50), rule("money", 80), rule("commits", 50)];
        let text = order_text(&order, whole, vec![rule("db", 60)]);
        let places = [
            "1. What the user asks for.",
            "2. Rules for certain paths.",
            "3. Instructions for the whole project",
            "6. What an installed plugin says.",
            "- `money.md`: 80\n- `commits.md`: 50\n- `tests.md`: 50\n",
        ]
        .map(|part| text.find(part).unwrap_or_else(|| panic!("{part}: {text}")));
        assert!(places.is_sorted());
        // The only rule for certain paths needs no number.
        assert!(!text.contains("db.md"));
    }
}
