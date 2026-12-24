//! What happens when the limit of the user's Claude plan is reached: the work waits, and goes on after it when the user
//! wants that.

use std::collections::BTreeMap;

use lodestone_domain::{Id, ProjectStatus, Timestamp};
use lodestone_store::{Store, StoreError};

use crate::schedule::Scheduler;

/// The app setting that says whether work goes on by itself after a limit.
const GOES_ON: &str = "go_on_after_plan_limit";
/// The app setting with the projects that wait, each with the end of its limit.
const WAITING: &str = "waiting_for_plan_limit";
/// Claude Code says to the second when a limit ends. A little later is safer.
const MARGIN_MS: i64 = 60_000;

/// Why a task is paused whose session met the limit. It goes on as soon as its project does.
pub(crate) const PAUSED_BY_LIMIT: &str =
    "The limit of your Claude plan was reached. It goes on where it was.";

/// Whether work goes on by itself after a limit. Not before the user says so.
pub async fn goes_on_after_limit(store: &Store) -> Result<bool, StoreError> {
    Ok(store.get_setting(GOES_ON).await?.unwrap_or(false))
}

impl Scheduler {
    /// Lets work go on by itself after a limit, or not. Without it nothing waits any more.
    pub async fn go_on_after_limit(&self, on: bool) -> Result<(), StoreError> {
        let _desk = self.desk.lock().await;
        self.store.set_setting(GOES_ON, &on).await?;
        if !on {
            let nobody = BTreeMap::<Id, Timestamp>::new();
            self.store.set_setting(WAITING, &nobody).await?;
        }
        Ok(())
    }

    /// Pauses a project that met the limit, and notes when it can go on. The caller holds the desk.
    pub(crate) async fn wait_for_limit(
        &self,
        project_id: &str,
        until: Timestamp,
        why: &str,
    ) -> Result<(), StoreError> {
        if !goes_on_after_limit(&self.store).await? {
            self.pause_now(project_id, Some(why)).await?;
            return Ok(());
        }
        if self.store.get_project(project_id).await?.status != ProjectStatus::Running {
            // The user paused it meanwhile, or another task was first.
            return Ok(());
        }
        let why = format!("{why} Lodestone goes on by itself then.");
        self.pause_now(project_id, Some(&why)).await?;
        let mut waiting = self.waiting().await?;
        waiting.insert(project_id.to_owned(), until.saturating_add(MARGIN_MS));
        self.store.set_setting(WAITING, &waiting).await
    }

    /// The projects whose limit is over at `now`. Each is given once.
    pub async fn over_limits(&self, now: Timestamp) -> Result<Vec<Id>, StoreError> {
        let _desk = self.desk.lock().await;
        let waiting = self.waiting().await?;
        let (over, waits): (BTreeMap<_, _>, BTreeMap<_, _>) =
            waiting.into_iter().partition(|(_, until)| *until <= now);
        if over.is_empty() {
            return Ok(vec![]);
        }
        self.store.set_setting(WAITING, &waits).await?;
        let paused = self
            .store
            .list_projects_by_status(ProjectStatus::Paused)
            .await?;
        let still = paused.into_iter().map(|p| p.id);
        Ok(still.filter(|id| over.contains_key(id)).collect())
    }

    /// Says why a project did not go on after its limit.
    pub async fn stays_paused(&self, project_id: &str, why: &str) -> Result<(), StoreError> {
        let _desk = self.desk.lock().await;
        if self.store.get_project(project_id).await?.status == ProjectStatus::Paused {
            let to = ProjectStatus::Paused;
            self.store
                .set_project_status(project_id, to, Some(why))
                .await?;
        }
        Ok(())
    }

    /// The user decided about this project, so it waits for nothing by itself.
    pub(crate) async fn waits_no_more(&self, project_id: &str) -> Result<(), StoreError> {
        let mut waiting = self.waiting().await?;
        if waiting.remove(project_id).is_some() {
            self.store.set_setting(WAITING, &waiting).await?;
        }
        Ok(())
    }

    async fn waiting(&self) -> Result<BTreeMap<Id, Timestamp>, StoreError> {
        Ok(self.store.get_setting(WAITING).await?.unwrap_or_default())
    }
}
