//! The environment that the user's own programs get.
//!
//! An AppImage points variables such as `PYTHONHOME`, `LD_LIBRARY_PATH` and `GTK_PATH` at the libraries that it brings, for its
//! own program. Whatever that program starts gets them too: then no Python script works, and an editor loads the wrong
//! libraries. So Claude Code, git, the checks of a project, editors and terminals get the environment as it was before.

use std::ffi::{OsStr, OsString};
use std::process::Command;
use std::sync::OnceLock;

/// Set by an AppImage itself, whatever their value is.
const ITS_OWN: [&str; 6] = [
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "GTK_THEME",
    "PYTHONDONTWRITEBYTECODE",
];

/// One variable, and what it was before. `None` when it was not there.
type Before = (OsString, Option<OsString>);

/// Gives a program the environment of the user, without what an AppImage added to it. Call it before other variables are set.
pub fn as_the_user_has_it(command: &mut Command) {
    for (name, value) in changed() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

/// One variable as the user has it. Ask here, and not `std::env`, when a program is to get a changed value of it.
pub fn var_of_the_user(name: &str) -> Option<OsString> {
    match changed().iter().find(|(changed, _)| changed == name) {
        Some((_, before)) => before.clone(),
        None => std::env::var_os(name),
    }
}

/// What the AppImage changed for this program. Nothing when it is not one.
fn changed() -> &'static [Before] {
    static BEFORE: OnceLock<Vec<Before>> = OnceLock::new();
    BEFORE.get_or_init(|| match std::env::var_os("APPDIR") {
        Some(appdir) => before(&appdir, std::env::vars_os()),
        None => Vec::new(),
    })
}

/// The variables that an AppImage in `appdir` changed, as they were before.
fn before(appdir: &OsStr, now: impl Iterator<Item = (OsString, OsString)>) -> Vec<Before> {
    // Without a folder, everything would begin with it.
    let Some(appdir) = appdir.to_str().filter(|dir| dir.len() > 1) else {
        return Vec::new();
    };
    let inside = |part: &str| {
        part.strip_prefix(appdir)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    now.filter_map(|(name, value)| {
        if ITS_OWN.iter().any(|own| name == *own) {
            return Some((name, None));
        }
        let parts: Vec<&str> = value.to_str()?.split(':').collect();
        if !parts.iter().any(|part| inside(part)) {
            return None;
        }
        let rest: Vec<&str> = parts
            .into_iter()
            .filter(|part| !part.is_empty() && !inside(part))
            .collect();
        Some((name, (!rest.is_empty()).then(|| rest.join(":").into())))
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(appdir: &str, name: &str, value: &str) -> Option<Option<String>> {
        let now = std::iter::once((name.into(), value.into()));
        let mut found = before(OsStr::new(appdir), now);
        let (_, value) = found.pop()?;
        Some(value.map(|v| v.into_string().expect("it is text")))
    }

    #[test]
    fn what_points_only_into_the_appimage_goes() {
        let gone = Some(None);
        assert_eq!(
            of("/tmp/.mount_L", "PYTHONHOME", "/tmp/.mount_L/usr/"),
            gone
        );
        assert_eq!(
            of(
                "/tmp/.mount_L",
                "GTK_PATH",
                "/tmp/.mount_L//usr/lib/gtk-3.0"
            ),
            gone
        );
        // It was not set before, so nothing stands after the last colon.
        let libraries = "/tmp/.mount_L/usr/lib/:/tmp/.mount_L/lib64/:";
        assert_eq!(of("/tmp/.mount_L", "LD_LIBRARY_PATH", libraries), gone);
        assert_eq!(of("/tmp/.mount_L", "GTK_THEME", "Adwaita:dark"), gone);
    }

    #[test]
    fn what_the_user_had_stays() {
        let path = "/tmp/.mount_L/usr/bin/:/home/you/bin:/usr/bin";
        let mine = Some(Some("/home/you/bin:/usr/bin".to_owned()));
        assert_eq!(of("/tmp/.mount_L", "PATH", path), mine);
        assert_eq!(of("/tmp/.mount_L", "PYTHONPATH", "/work/lib"), None);
        // Another folder whose name only begins like it.
        assert_eq!(
            of("/tmp/.mount_L", "PYTHONPATH", "/tmp/.mount_Lx/lib"),
            None
        );
        assert_eq!(of("", "PYTHONPATH", "/work/lib"), None);
        assert_eq!(of("/", "PYTHONPATH", "/work/lib"), None);
    }
}
