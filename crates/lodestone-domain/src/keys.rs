//! Task keys such as `BIL-32`, a project's prefix and a task's number, and the names of branches.

/// Longest prefix, in characters.
pub const MAX_PREFIX_CHARS: usize = 8;

/// Letters taken from the project's name.
const LETTERS_FROM_NAME: usize = 3;

/// Prefix for a name without enough Latin letters, such as one in Persian or Chinese.
const FALLBACK: &str = "TASK";

/// Makes a prefix from a project's name (`billing-api` → `BIL`). When `is_taken` says another
/// project has it, a number follows: `BIL2`, `BIL3`.
pub fn prefix_for(name: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let base = prefix_from_name(name);
    if !is_taken(&base) {
        return base;
    }
    (2u32..)
        .map(|n| format!("{base}{n}"))
        .find(|prefix| !is_taken(prefix))
        .unwrap_or(base)
}

fn prefix_from_name(name: &str) -> String {
    let prefix: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .skip_while(char::is_ascii_digit)
        .take(LETTERS_FROM_NAME)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if prefix.len() < 2 {
        FALLBACK.to_owned()
    } else {
        prefix
    }
}

/// Longest part of a branch's name that comes from the request, in characters.
const MAX_BRANCH_WORDS: usize = 32;

/// The branch for a plan: words of the request, and the end of a new `id`, which makes it the only
/// one with that name (`lodestone/many-currencies-7k2q`).
pub fn branch_for(request: &str, id: &str) -> String {
    let mut slug = String::new();
    for word in request.split(|c: char| !c.is_ascii_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        if slug.len() + word.len() > MAX_BRANCH_WORDS {
            break;
        }
        slug.push_str(&word.to_ascii_lowercase());
        slug.push('-');
    }
    if slug.is_empty() {
        slug.push_str("plan-");
    }
    let end = id.len().saturating_sub(4);
    format!("lodestone/{slug}{}", id[end..].to_ascii_lowercase())
}

/// Checks a prefix the user typed and returns it in capitals, or a readable reason.
pub fn parse_prefix(typed: &str) -> Result<String, String> {
    let prefix = typed.trim().to_ascii_uppercase();
    let fits = (2..=MAX_PREFIX_CHARS).contains(&prefix.chars().count());
    let plain = prefix.chars().all(|c| c.is_ascii_alphanumeric());
    if fits && plain && prefix.starts_with(|c: char| c.is_ascii_alphabetic()) {
        Ok(prefix)
    } else {
        Err(format!(
            "A task prefix has 2 to {MAX_PREFIX_CHARS} letters or digits and starts with a letter, like BIL."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_named_after_the_request() {
        let name = |request: &str| branch_for(request, "01JABCDE7K2Q");
        assert_eq!(name("Many currencies!"), "lodestone/many-currencies-7k2q");
        assert_eq!(
            name("Invoices in the customer's own currency, with rates"),
            "lodestone/invoices-in-the-customer-s-own-7k2q"
        );
        for foreign in ["چند ارز", "", "../..", &"x".repeat(50)] {
            assert_eq!(name(foreign), "lodestone/plan-7k2q");
        }
    }

    #[test]
    fn a_prefix_comes_from_the_name() {
        let free = |name: &str| prefix_for(name, |_| false);
        assert_eq!(free("billing-api"), "BIL");
        assert_eq!(free("a-b c"), "ABC");
        assert_eq!(free("Go"), "GO");
        assert_eq!(free("3d-viewer"), "DVI");
        for short in ["x", "42", "پروژه", ""] {
            assert_eq!(free(short), "TASK", "{short}");
        }
    }

    #[test]
    fn a_taken_prefix_gets_a_number() {
        let taken = ["BIL", "BIL2"];
        assert_eq!(prefix_for("billing", |p| taken.contains(&p)), "BIL3");
    }

    #[test]
    fn a_made_prefix_is_always_valid() {
        for name in ["billing-api", "x", "3d", "پروژه"] {
            let made = prefix_for(name, |p| !p.ends_with("99"));
            assert_eq!(parse_prefix(&made), Ok(made.clone()));
        }
    }

    #[test]
    fn a_typed_prefix_is_checked() {
        assert_eq!(parse_prefix(" pay2 "), Ok("PAY2".into()));
        assert!(parse_prefix("ABCDEFGH").is_ok());
        for bad in ["", "A", "ABCDEFGHI", "2PAY", "PA-Y", "PA Y", "پرو"] {
            let reason = parse_prefix(bad).unwrap_err();
            assert!(reason.contains("2 to 8"), "{bad}");
        }
    }
}
