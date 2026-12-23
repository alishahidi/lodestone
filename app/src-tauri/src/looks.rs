//! Sources that were read a moment ago. What the user has seen is taken from here, and not read again: a
//! folder can change in between.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use lodestone_library::SourceLook;
use lodestone_store::new_id;

/// More than anybody compares at one time.
const MOST: usize = 5;

/// The last sources that were read, the newest at the end.
#[derive(Debug, Default)]
pub struct Looks(Mutex<VecDeque<(String, Arc<SourceLook>)>>);

impl Looks {
    /// Keeps a source, and gives the id that names it.
    pub fn keep(&self, look: SourceLook) -> (String, Arc<SourceLook>) {
        let (id, look) = (new_id(), Arc::new(look));
        let mut looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if looks.len() == MOST {
            looks.pop_front();
        }
        looks.push_back((id.clone(), look.clone()));
        (id, look)
    }

    /// A source that was kept. `None` when it was too long ago.
    pub fn get(&self, id: &str) -> Option<Arc<SourceLook>> {
        let looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let found = looks.iter().find(|(known, _)| known == id);
        found.map(|(_, look)| look.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lodestone_domain::SourceKind;

    #[tokio::test]
    async fn only_the_last_ones_are_kept() {
        let look = lodestone_library::look_at(SourceKind::BuiltIn, "").await;
        let look = look.unwrap();
        let looks = Looks::default();
        let ids: Vec<String> = (0..=MOST).map(|_| looks.keep(look.clone()).0).collect();
        assert!(looks.get(&ids[0]).is_none());
        assert!(ids[1..].iter().all(|id| looks.get(id).is_some()));
    }
}
