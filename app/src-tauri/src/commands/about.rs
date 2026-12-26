//! What Lodestone says about itself: its version, whether that is an early one, and the system it runs on.

use std::path::{Path, PathBuf};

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
        Some(came_here().in_words().to_owned()),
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

/// How a Lodestone came to a computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CameAs {
    /// A `.deb` or a `.rpm`.
    Package,
    /// An AppImage, also one that runs unpacked.
    AppImage,
    /// Somebody built it.
    Source,
}

impl CameAs {
    fn in_words(self) -> &'static str {
        match self {
            Self::Package => "package",
            Self::AppImage => "AppImage",
            Self::Source => "built from source",
        }
    }
}

/// How this program came here.
pub(crate) fn came_here() -> CameAs {
    let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
    // The path of the program has no links in it, so the folder may have none either.
    let appdir = appdir.map(|dir| dir.canonicalize().unwrap_or(dir));
    came_as(appdir.as_deref(), std::env::current_exe().ok().as_deref())
}

/// `appdir` is the folder of an AppImage, mounted or unpacked. A program outside of it only inherited the variable, for example
/// from a terminal that is an AppImage itself.
fn came_as(appdir: Option<&Path>, program: Option<&Path>) -> CameAs {
    let is_in = |dir: &Path| program.is_some_and(|p| p.starts_with(dir));
    if appdir.is_some_and(|dir| dir.parent().is_some() && is_in(dir)) {
        CameAs::AppImage
    } else if is_in(Path::new("/usr")) {
        CameAs::Package
    } else {
        CameAs::Source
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
    }

    #[test]
    fn an_appimage_is_known_also_when_it_runs_unpacked() {
        let came = |appdir: Option<&'static str>, program| {
            came_as(appdir.map(Path::new), Some(Path::new(program)))
        };
        let mounted = "/tmp/.mount_LodeAb";
        let unpacked = "/tmp/appimage_extracted_1f";
        assert_eq!(
            came(Some(mounted), "/tmp/.mount_LodeAb/usr/bin/lodestone-app"),
            CameAs::AppImage
        );
        assert_eq!(
            came(
                Some(unpacked),
                "/tmp/appimage_extracted_1f/usr/bin/lodestone-app"
            ),
            CameAs::AppImage
        );
        assert_eq!(came(None, "/usr/bin/lodestone-app"), CameAs::Package);
        // Started from a terminal that is an AppImage.
        assert_eq!(
            came(Some(mounted), "/usr/bin/lodestone-app"),
            CameAs::Package
        );
        assert_eq!(came(Some("/"), "/usr/bin/lodestone-app"), CameAs::Package);
        assert_eq!(came(None, "/work/target/debug/a"), CameAs::Source);
    }
}
