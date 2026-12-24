//! Files and pictures that belong to a request.

use serde::{Deserialize, Serialize};

use crate::Id;

/// The request that a file is attached to, by the place where it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum AttachedTo {
    /// The next request, or the one that is planned, of a project.
    Project(Id),
    /// The next request for several projects of a workspace.
    Workspace(Id),
    /// A request for several projects that is there already.
    Change(Id),
}

/// A file that is attached, without its content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AttachedFile {
    /// Its id.
    pub id: i64,
    /// Its name, which no other file of the request has.
    pub name: String,
    /// Its type, such as `image/png`. `None` for a text.
    pub media_type: Option<String>,
    /// How long it is.
    pub bytes: i64,
}
