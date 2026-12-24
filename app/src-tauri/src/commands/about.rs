//! What Lodestone says about itself: its version, whether that is an early one, and the system it runs on.

use std::path::Path;

use serde::Serialize;
use tauri::State;

use crate::error::AppResult;
use crate::state::AppState;

/// This Lodestone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
pub struct About {
    /// Its version, such as `0.1.0-alpha.1`.
    pub version: String,
    /// `alpha`, `beta` or another word for a version that is not final. `None` for a final one.
    pub stage: Option<String>,
    /// The system in words for a report, without the name of the computer or of the user.
    pub system: String,
    /// Where the database, the logs and the backups are.
    pub data_dir: String,
}

/// What Lodestone is, and what it runs on.
#[tauri::command]
pub async fn about_app(state: State<'_, AppState>) -> AppResult<About> {
    let version = env!("CARGO_PKG_VERSION");
    Ok(About {
        version: version.to_owned(),
        stage: stage_of(version),
        system: system(),
        data_dir: state.data_dir().display().to_string(),
    })
}

/// The first word after the `-` of a version: `alpha` for `0.1.0-alpha.1`.
fn stage_of(version: &str) -> Option<String> {
    let (_, early) = version.split('+').next()?.split_once('-')?;
    early.split('.').next().map(str::to_owned)
}

/// "Ubuntu 24.04.1 LTS, x86_64, GNOME, wayland, AppImage".
fn system() -> String {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let variable = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let parts = [
        Some(system_name(&release).unwrap_or_else(|| std::env::consts::OS.to_owned())),
        Some(std::env::consts::ARCH.to_owned()),
        variable("XDG_CURRENT_DESKTOP"),
        variable("XDG_SESSION_TYPE"),
        Some(
            came_as(
                variable("APPIMAGE").is_some(),
                std::env::current_exe().ok().as_deref(),
            )
            .to_owned(),
        ),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// The name for people in `/etc/os-release`.
fn system_name(release: &str) -> Option<String> {
    let line = release
        .lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))?;
    let name = line.trim().trim_matches('"');
    (!name.is_empty()).then(|| name.to_owned())
}

/// How this program came here.
fn came_as(is_appimage: bool, program: Option<&Path>) -> &'static str {
    if is_appimage {
        "AppImage"
    } else if program.is_some_and(|p| p.starts_with("/usr")) {
        "package"
    } else {
        "built from source"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_version_that_is_not_final_has_a_stage() {
        let stage = |v| stage_of(v);
        assert_eq!(stage("0.1.0-alpha.1").as_deref(), Some("alpha"));
        assert_eq!(stage("0.1.0-beta").as_deref(), Some("beta"));
        assert_eq!(stage("0.1.0"), None);
        assert_eq!(stage("0.1.0+build-7"), None);
    }

    #[test]
    fn the_system_is_named_as_people_know_it() {
        let release = "ID=ubuntu\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nVERSION_ID=\"24.04\"\n";
        assert_eq!(system_name(release).as_deref(), Some("Ubuntu 24.04.1 LTS"));
        assert_eq!(system_name("ID=x\n"), None);
        assert_eq!(
            came_as(true, Some(Path::new("/tmp/.mount/usr/bin/a"))),
            "AppImage"
        );
        assert_eq!(
            came_as(false, Some(Path::new("/usr/bin/lodestone-app"))),
            "package"
        );
        assert_eq!(
            came_as(false, Some(Path::new("/work/target/debug/a"))),
            "built from source"
        );
    }
}
