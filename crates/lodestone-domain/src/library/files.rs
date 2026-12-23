//! The files that belong to an item. They can come from a stranger, so every path must be safe to write.

use super::check::{is_windows_name, MAX_TEXT};
use super::ItemFile;

/// Most files of one item.
pub const MAX_FILES: usize = 100;

/// The longest text of all files of an item together, in bytes.
const MAX_ALL: usize = 1_000_000;

/// Checks the files of an item, and cleans up their paths.
pub(super) fn check_files(files: &mut [ItemFile]) -> Result<(), String> {
    if files.len() > MAX_FILES {
        return Err(format!("An item has at most {MAX_FILES} files."));
    }
    for file in files.iter_mut() {
        file.path = file_path(&file.path)?;
        if file.text.len() > MAX_TEXT {
            let kilobytes = MAX_TEXT / 1_000;
            return Err(format!("{} is longer than {kilobytes} kB.", file.path));
        }
        if file.text.contains('\0') {
            return Err(format!("{} is not a text.", file.path));
        }
    }
    if files.iter().map(|f| f.text.len()).sum::<usize>() > MAX_ALL {
        return Err("The files are longer than 1 MB together.".into());
    }
    // Some disks do not tell capitals from small letters.
    let paths: Vec<String> = files.iter().map(|f| f.path.to_lowercase()).collect();
    for (at, path) in paths.iter().enumerate() {
        let folder = format!("{path}/");
        let mut others = paths.iter().enumerate();
        if others.any(|(n, other)| n != at && (other == path || other.starts_with(&folder))) {
            return Err(format!("{} is there twice.", files[at].path));
        }
    }
    Ok(())
}

fn file_path(path: &str) -> Result<String, String> {
    let path = path.trim().trim_start_matches("./");
    let wrong = |why: &str| Err(format!("\"{path}\" cannot be a file of an item: {why}."));
    if path.is_empty() || path.starts_with(['/', '~']) || path.contains(['\\', ':']) {
        return wrong("write it from the folder of the item, with /");
    }
    if path.contains(|c: char| c.is_control() || "*?\"<>|".contains(c)) {
        return wrong("it has a character that is not allowed");
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return wrong("it leads out of the folder");
        }
        let stem = part.split('.').next().unwrap_or_default();
        if part.eq_ignore_ascii_case(".git") || part.ends_with(['.', ' ']) || is_windows_name(stem)
        {
            return wrong("a file cannot have this name");
        }
    }
    Ok(path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(paths: &[&str]) -> Result<Vec<String>, String> {
        let file = |path: &&str| ItemFile {
            path: (*path).to_owned(),
            text: String::new(),
            executable: false,
        };
        let mut files: Vec<ItemFile> = paths.iter().map(file).collect();
        check_files(&mut files)?;
        Ok(files.into_iter().map(|f| f.path).collect())
    }

    #[test]
    fn a_file_stays_in_the_folder_of_its_item() {
        let fine = checked(&["./scripts/check.py", "scripts/a b.md", "x"]).unwrap();
        assert_eq!(fine, ["scripts/check.py", "scripts/a b.md", "x"]);
        for bad in [
            "",
            "/etc/x",
            "../x",
            "a/../../x",
            "a//b",
            "a/",
            "~/x",
            "C:x",
            "a\\b",
            ".git/config",
            "a/.GIT/hooks/x",
            "con.txt",
            "a.",
            "a\nb",
            "*.md",
        ] {
            assert!(checked(&[bad]).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn two_files_cannot_be_in_one_place() {
        assert!(checked(&["a.md", "A.md"]).is_err());
        assert!(checked(&["a", "a/b"]).is_err());
        assert!(checked(&["a", "a.b", "ab"]).is_ok());
        let many: Vec<String> = (0..=MAX_FILES).map(|n| n.to_string()).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(checked(&many).is_err());
    }

    #[test]
    fn a_file_is_a_text_of_a_sensible_length() {
        let file = |text: String| ItemFile {
            path: "a".into(),
            text,
            executable: false,
        };
        assert!(check_files(&mut [file("x".repeat(MAX_TEXT))]).is_ok());
        assert!(check_files(&mut [file("x".repeat(MAX_TEXT + 1))]).is_err());
        assert!(check_files(&mut [file("a\0b".into())]).is_err());
        let mut many: Vec<ItemFile> = (0..6)
            .map(|n| ItemFile {
                path: n.to_string(),
                ..file("x".repeat(MAX_TEXT))
            })
            .collect();
        assert!(check_files(&mut many).is_err());
    }
}
