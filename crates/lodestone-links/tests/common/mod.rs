//! Projects on disk, for the tests.
#![allow(dead_code, reason = "each test file uses its own part")]

use std::fs;
use std::path::{Path, PathBuf};

use lodestone_domain::LinkKind;
use lodestone_links::{find, FoundDraft, Place};

pub struct Projects {
    dir: tempfile::TempDir,
    pub places: Vec<Place>,
}

impl Projects {
    pub fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("the test can be set up"),
            places: vec![],
        }
    }

    /// A project with these files. Its id is its name.
    pub fn with(mut self, name: &str, files: &[(&str, &str)]) -> Self {
        let root = self.dir.path().join(name);
        fs::create_dir_all(&root).expect("the test can be set up");
        for (path, text) in files {
            write(&root.join(path), text);
        }
        self.places.push(Place {
            id: name.into(),
            name: name
                .rsplit('/')
                .next()
                .expect("the test can be set up")
                .into(),
            root,
            branches: vec![],
        });
        self
    }

    pub fn links(&self) -> Vec<FoundDraft> {
        let found = find(&self.places);
        assert_eq!(found.notes, Vec::<String>::new());
        found.links
    }

    pub fn root(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

pub fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("the test can be set up"))
        .expect("the test can be set up");
    fs::write(path, text).expect("the test can be set up");
}

/// From, to, kind and title.
pub fn short(links: &[FoundDraft]) -> Vec<(&str, &str, LinkKind, &str)> {
    let short = |l| {
        let l: &FoundDraft = l;
        (&*l.from_id, &*l.to_id, l.kind, &*l.title)
    };
    links.iter().map(short).collect()
}
