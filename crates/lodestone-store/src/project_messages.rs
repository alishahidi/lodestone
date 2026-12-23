//! What the tasks of one project tell a linked project.

use std::collections::HashMap;

use lodestone_domain::messages::{message_text, state_of};
use lodestone_domain::{
    Id, LinkKind, LinkedTask, MessageState, ProjectMessage, Timestamp, ToldProject,
};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::events::{event_kinds, insert_event, NewEvent};
use crate::rows::parse;
use crate::{new_id, now_ms, Store, StoreError, StoreResult};

/// One link of a project, as seen from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedProject {
    /// The other project.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// The start of its task keys, which is unique in the workspace. Names are not.
    pub key_prefix: String,
    /// How one depends on the other.
    pub kind: LinkKind,
    /// What the link is about.
    pub title: String,
    /// True when the other project is the one that uses something.
    pub uses_this: bool,
}

impl Store {
    /// Every link of a project, as seen from it, by the name of the other one.
    pub async fn linked_projects(&self, project_id: &str) -> StoreResult<Vec<LinkedProject>> {
        let rows = sqlx::query!(
            r#"SELECT p.id, p.name, p.key_prefix, l.kind, l.title, l.from_id = ?1 AS "uses_this!: bool"
               FROM project_links l
               JOIN projects p ON p.id = CASE l.from_id WHEN ?1 THEN l.to_id ELSE l.from_id END
               WHERE l.from_id = ?1 OR l.to_id = ?1 ORDER BY p.name, p.id, l.created_at, l.rowid"#,
            project_id
        )
        .fetch_all(&self.pool)
        .await?;
        let links = rows.into_iter().map(|r| {
            Ok(LinkedProject {
                kind: parse(&r.kind)?,
                id: r.id,
                name: r.name,
                key_prefix: r.key_prefix,
                title: r.title,
                uses_this: r.uses_this,
            })
        });
        links.collect()
    }

    /// Keeps what a task tells a linked project. A task has one message for each project: a new one takes the place
    /// of the one before, unless the user dismissed that. The same words again change nothing.
    pub async fn leave_message(&self, task_id: &str, to_id: &str, text: &str) -> StoreResult<()> {
        let text = message_text(text).map_err(StoreError::Invalid)?;
        let task = self.get_task(task_id).await?;
        let from = self.get_project(&task.project_id).await?;
        let to = self.get_project(to_id).await?;
        let mut tx = self.begin_write().await?;
        let linked = sqlx::query_scalar!(
            "SELECT id FROM project_links WHERE (from_id = ?1 AND to_id = ?2) OR (from_id = ?2 AND to_id = ?1) LIMIT 1",
            from.id,
            to.id
        );
        if linked.fetch_optional(&mut *tx).await?.is_none() {
            let why = format!("{} has no link with {}.", from.name, to.name);
            return Err(StoreError::Invalid(why));
        }
        let now = now_ms();
        let same = sqlx::query!(
            r#"SELECT m.id, m.dismissed_at IS NOT NULL AS "is_dismissed!: bool",
                    EXISTS (SELECT 1 FROM project_message_times t WHERE t.message_id = m.id AND t.until_at IS NULL) AS "is_said!: bool"
               FROM project_messages m WHERE m.task_id = ? AND m.to_id = ? AND m.text = ? LIMIT 1"#,
            task_id,
            to_id,
            text
        );
        let same = same.fetch_optional(&mut *tx).await?;
        if same.as_ref().is_some_and(|m| m.is_said && !m.is_dismissed) {
            return Ok(());
        }
        end_message(&mut tx, task_id, to_id, now).await?;
        if same.as_ref().is_some_and(|m| m.is_dismissed) {
            tx.commit().await?;
            return Ok(());
        }
        let id = match same {
            Some(m) => m.id,
            None => {
                let id = new_id();
                sqlx::query!(
                    "INSERT INTO project_messages (id, from_id, to_id, task_id, text, sent_at) VALUES (?, ?, ?, ?, ?, ?)",
                    id,
                    from.id,
                    to.id,
                    task_id,
                    text,
                    now
                )
                .execute(&mut *tx)
                .await?;
                id
            }
        };
        begin_message(&mut tx, &id, now).await?;
        let told = json!({ "to": to.name, "text": text });
        let told = NewEvent::new(
            event_kinds::PROJECT_TOLD,
            Some(&from.id),
            Some(task_id),
            told,
        );
        insert_event(&mut tx, &told).await?;
        let heard = json!({ "from": from.name, "task": task.key, "text": text });
        let heard = NewEvent::new(event_kinds::PROJECT_HEARD, Some(&to.id), None, heard);
        insert_event(&mut tx, &heard).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Takes back what a task told a linked project. Gives whether there was something.
    pub async fn withdraw_message(&self, task_id: &str, to_id: &str) -> StoreResult<bool> {
        let mut tx = self.begin_write().await?;
        let was_said = end_message(&mut tx, task_id, to_id, now_ms()).await?;
        tx.commit().await?;
        Ok(was_said)
    }

    /// What a task tells each project that it ever told something, by the name of the project.
    pub async fn told_by(&self, task_id: &str) -> StoreResult<Vec<ToldProject>> {
        let rows = sqlx::query!(
            r#"SELECT p.name, (SELECT s.text FROM project_messages s JOIN project_message_times t ON t.message_id = s.id
                    WHERE s.task_id = ?1 AND s.to_id = p.id AND t.until_at IS NULL
                    ORDER BY t.from_at DESC, s.rowid DESC LIMIT 1) AS "text?: String"
               FROM projects p WHERE p.id IN (SELECT to_id FROM project_messages WHERE task_id = ?1)
               ORDER BY p.name, p.id"#,
            task_id
        )
        .fetch_all(&self.pool)
        .await?;
        let told = rows.into_iter().map(|r| ToldProject {
            project: r.name,
            text: r.text,
        });
        Ok(told.collect())
    }

    /// Every message between the projects of a workspace, the newest first.
    pub async fn list_project_messages(
        &self,
        workspace_id: &str,
    ) -> StoreResult<Vec<ProjectMessage>> {
        let ids = sqlx::query_scalar!(
            "SELECT id FROM projects WHERE workspace_id = ?",
            workspace_id
        );
        let mut tx = self.pool.begin().await?;
        let ids = ids.fetch_all(&mut *tx).await?;
        let mut all = Vec::new();
        for id in ids {
            all.extend(read_messages(&mut tx, &id).await?);
        }
        all.sort_by(|a, b| (b.sent_at, &b.id).cmp(&(a.sent_at, &a.id)));
        Ok(all)
    }

    /// Every message for a project, the oldest first.
    pub async fn messages_for(&self, project_id: &str) -> StoreResult<Vec<ProjectMessage>> {
        let mut tx = self.pool.begin().await?;
        read_messages(&mut tx, project_id).await
    }

    /// One message.
    pub async fn get_project_message(&self, id: &str) -> StoreResult<ProjectMessage> {
        let mut tx = self.pool.begin().await?;
        read_message(&mut tx, id).await
    }

    /// Notes that the session of a task was told these messages. One that is gone meanwhile is left out.
    pub async fn messages_told(&self, ids: &[Id], task_id: &str) -> StoreResult<()> {
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        for id in ids {
            sqlx::query!(
                "INSERT OR IGNORE INTO project_message_readers (message_id, task_id, told_at)
                 SELECT id, ?, ? FROM project_messages WHERE id = ?",
                task_id,
                now,
                id
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Nobody is told this message any more. One that was read already cannot be taken back.
    pub async fn dismiss_message(&self, id: &str) -> StoreResult<ProjectMessage> {
        let now = now_ms();
        let mut tx = self.begin_write().await?;
        let message = read_message(&mut tx, id).await?;
        refuse_taken_back(&message)?;
        if message.state == MessageState::Read {
            let why = "This message was read already.";
            return Err(StoreError::Invalid(why.into()));
        }
        sqlx::query!(
            "UPDATE project_messages SET dismissed_at = ? WHERE id = ? AND dismissed_at IS NULL",
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        let message = read_message(&mut tx, id).await?;
        tx.commit().await?;
        Ok(message)
    }

    /// The next task that starts is told this message, also when it was dismissed or read before.
    pub async fn tell_message_again(&self, id: &str) -> StoreResult<ProjectMessage> {
        let mut tx = self.begin_write().await?;
        refuse_taken_back(&read_message(&mut tx, id).await?)?;
        sqlx::query!(
            "UPDATE project_messages SET dismissed_at = NULL WHERE id = ?",
            id
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM project_message_readers WHERE message_id = ?
             AND task_id IN (SELECT id FROM tasks WHERE status = 'done')",
            id
        )
        .execute(&mut *tx)
        .await?;
        let message = read_message(&mut tx, id).await?;
        tx.commit().await?;
        Ok(message)
    }

    /// Takes back what a task told other projects, because its work was thrown away. What the user dismissed stays, so
    /// that the same words do not come back.
    pub async fn take_back_messages(&self, task_id: &str) -> StoreResult<()> {
        let now = now_ms();
        sqlx::query!(
            "UPDATE project_message_times SET until_at = ? WHERE until_at IS NULL
             AND message_id IN (SELECT id FROM project_messages WHERE task_id = ? AND dismissed_at IS NULL)",
            now,
            task_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

/// The task does not say its message for a project any more. What the user dismissed stays as it is. Gives whether there
/// was one.
async fn end_message(
    tx: &mut SqliteConnection,
    task_id: &str,
    to_id: &str,
    now: Timestamp,
) -> StoreResult<bool> {
    let ended = sqlx::query!(
        "UPDATE project_message_times SET until_at = ? WHERE until_at IS NULL AND message_id IN
            (SELECT id FROM project_messages WHERE task_id = ? AND to_id = ? AND dismissed_at IS NULL)",
        now,
        task_id,
        to_id
    )
    .execute(tx)
    .await?;
    Ok(ended.rows_affected() > 0)
}

/// From now on the task says this message.
async fn begin_message(tx: &mut SqliteConnection, id: &str, now: Timestamp) -> StoreResult<()> {
    sqlx::query!(
        "INSERT INTO project_message_times (message_id, from_at) VALUES (?, ?)",
        id,
        now
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// The task says again what it said at a checkpoint, and nothing else: its files go there.
pub(crate) async fn say_as_at(
    tx: &mut SqliteConnection,
    task_id: &str,
    checkpoint_id: &str,
) -> StoreResult<()> {
    let messages = sqlx::query!(
        r#"SELECT m.id,
                EXISTS (SELECT 1 FROM project_message_times t WHERE t.message_id = m.id AND t.until_at IS NULL) AS "is_said!: bool",
                EXISTS (SELECT 1 FROM project_message_times t WHERE t.message_id = m.id AND t.from_at <= c.created_at
                    AND (t.until_at IS NULL OR t.until_at > c.created_at)) AS "was_said!: bool"
           FROM project_messages m JOIN checkpoints c ON c.id = ? WHERE m.task_id = ? AND m.dismissed_at IS NULL"#,
        checkpoint_id,
        task_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let now = now_ms();
    for m in messages {
        match (m.is_said, m.was_said) {
            (false, true) => begin_message(tx, &m.id, now).await?,
            (true, false) => {
                sqlx::query!(
                    "UPDATE project_message_times SET until_at = ? WHERE until_at IS NULL AND message_id = ?",
                    now,
                    m.id
                )
                .execute(&mut *tx)
                .await?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Nobody can be told what its own task does not say any more.
fn refuse_taken_back(message: &ProjectMessage) -> StoreResult<()> {
    if message.state != MessageState::TakenBack {
        return Ok(());
    }
    let key = &message.from.key;
    let why = format!("{key} took this message back, so nobody else is told it.");
    Err(StoreError::Invalid(why))
}

async fn read_message(tx: &mut SqliteConnection, id: &str) -> StoreResult<ProjectMessage> {
    let to = sqlx::query_scalar!("SELECT to_id FROM project_messages WHERE id = ?", id);
    let to = to.fetch_optional(&mut *tx).await?;
    let gone = || StoreError::not_found("message", id);
    let all = read_messages(tx, &to.ok_or_else(gone)?).await?;
    all.into_iter().find(|m| m.id == id).ok_or_else(gone)
}

/// The messages for a project, the oldest first. One that its task does not say any more is there only when a task was
/// told it.
async fn read_messages(tx: &mut SqliteConnection, to_id: &str) -> StoreResult<Vec<ProjectMessage>> {
    // Those that a session has read, and those that wait for one that is not over.
    let rows = sqlx::query!(
        r#"SELECT r.message_id AS "message_id!", r.has_read AS "has_read!: bool", t.id, t.project_id, k.task_key AS "key!: String",
                t.title, t.status
           FROM (SELECT message_id, task_id, told_at AS at, 1 AS has_read FROM project_message_readers
                 UNION ALL
                 SELECT passes_on, task_id, sent_at, 0 FROM task_messages
                 WHERE passes_on IS NOT NULL AND heard_at IS NULL) r
           JOIN project_messages m ON m.id = r.message_id
           JOIN tasks t ON t.id = r.task_id JOIN task_keys k ON k.task_id = t.id
           WHERE m.to_id = ? AND (r.has_read OR t.status NOT IN ('done', 'skipped')) ORDER BY r.at, t.number"#,
        to_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut readers: HashMap<Id, Vec<LinkedTask>> = HashMap::new();
    let mut on_its_way: HashMap<Id, Vec<LinkedTask>> = HashMap::new();
    for r in rows {
        let task = LinkedTask {
            id: r.id,
            project_id: r.project_id,
            key: r.key,
            title: r.title,
            status: parse(&r.status)?,
        };
        let all = if r.has_read {
            &mut readers
        } else {
            &mut on_its_way
        };
        all.entry(r.message_id).or_default().push(task);
    }
    let rows = sqlx::query!(
        r#"SELECT m.id, m.to_id, m.text, m.sent_at, m.dismissed_at, t.id AS task_id, t.project_id,
                k.task_key AS "key!: String", t.title, t.status,
                EXISTS (SELECT 1 FROM project_message_times a WHERE a.message_id = m.id AND a.until_at IS NULL) AS "is_said!: bool"
           FROM project_messages m JOIN tasks t ON t.id = m.task_id JOIN task_keys k ON k.task_id = t.id
           WHERE m.to_id = ? ORDER BY m.sent_at, m.rowid"#,
        to_id
    )
    .fetch_all(tx)
    .await?;
    let messages = rows.into_iter().filter_map(|r| {
        let readers = readers.remove(&r.id).unwrap_or_default();
        let on_its_way = on_its_way.remove(&r.id).unwrap_or_default();
        if !r.is_said && readers.is_empty() && on_its_way.is_empty() {
            return None;
        }
        let status = match parse(&r.status) {
            Ok(status) => status,
            Err(e) => return Some(Err(e)),
        };
        Some(Ok(ProjectMessage {
            state: if r.is_said {
                state_of(status, &readers, r.dismissed_at.is_some())
            } else {
                MessageState::TakenBack
            },
            id: r.id,
            to_id: r.to_id,
            from: LinkedTask {
                id: r.task_id,
                project_id: r.project_id,
                key: r.key,
                title: r.title,
                status,
            },
            text: r.text,
            sent_at: r.sent_at,
            readers,
            on_its_way,
        }))
    });
    messages.collect()
}

#[cfg(test)]
mod tests {
    use lodestone_domain::TaskStatus::{Done, InProgress, NeedsHuman, Ready, Skipped, Verifying};
    use lodestone_domain::{LinkDraft, LinkKind, TaskStatus};

    use super::*;
    use crate::links::testing::{project, Setup};

    const RENAMED: &str = "InvoiceLine.amount became amountMinor.";

    impl Setup {
        async fn linked() -> Self {
            let s = Self::new().await;
            s.store.create_link(s.draft("Invoices")).await.unwrap();
            s
        }

        async fn moves(&self, task: &str, through: &[TaskStatus]) {
            for to in through {
                self.store.set_task_status(task, *to, None).await.unwrap();
            }
        }

        async fn done(&self, task: &str) {
            self.moves(task, &[Ready, InProgress, Verifying, Done])
                .await;
        }

        async fn for_web(&self) -> Vec<ProjectMessage> {
            self.store.messages_for(&self.web).await.unwrap()
        }

        async fn states(&self) -> Vec<MessageState> {
            self.for_web().await.iter().map(|m| m.state).collect()
        }
    }

    #[tokio::test]
    async fn a_message_waits_for_its_task_and_then_for_a_reader() {
        let s = Setup::linked().await;
        let from = s.task(&s.billing, "Rename the amount").await;
        s.store.leave_message(&from, &s.web, RENAMED).await.unwrap();
        let sent = s.for_web().await.remove(0);
        assert_eq!(
            (sent.state, sent.text.as_str()),
            (MessageState::Held, RENAMED)
        );
        assert_eq!(
            (sent.from.key.as_str(), &sent.from.project_id),
            ("BIL-1", &s.billing)
        );
        assert!(s.store.messages_for(&s.billing).await.unwrap().is_empty());
        s.done(&from).await;
        assert_eq!(s.states().await, [MessageState::Waiting]);

        // The first reader does not finish, so the next one is told too.
        let (one, two) = (s.task(&s.web, "Show").await, s.task(&s.web, "Sum").await);
        let ids = [sent.id.clone(), "gone".to_owned()];
        s.moves(&one, &[Ready, InProgress]).await;
        s.store.messages_told(&ids, &one).await.unwrap();
        s.moves(&one, &[NeedsHuman]).await;
        assert_eq!(s.states().await, [MessageState::Waiting]);
        s.store.messages_told(&ids, &two).await.unwrap();
        s.store.messages_told(&ids, &two).await.unwrap();
        s.done(&two).await;
        let read = s.for_web().await.remove(0);
        assert_eq!(read.state, MessageState::Read);
        let keys: Vec<_> = read.readers.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(keys, ["WEB-1", "WEB-2"]);

        let late = s.store.dismiss_message(&sent.id).await.unwrap_err();
        assert!(late.to_string().contains("read already"), "{late}");
        let again = s.store.tell_message_again(&sent.id).await.unwrap();
        assert_eq!(
            (again.state, again.readers.len()),
            (MessageState::Waiting, 1)
        );
        let all = s.store.list_project_messages(&s.workspace).await.unwrap();
        assert_eq!(all, [again]);
    }

    #[tokio::test]
    async fn a_task_has_one_message_for_each_project() {
        let s = Setup::linked().await;
        let from = s.task(&s.billing, "Rename the amount").await;
        let leave = |text: &'static str| s.store.leave_message(&from, &s.web, text);
        leave("amount is gone.").await.unwrap();
        leave(RENAMED).await.unwrap();
        leave(RENAMED).await.unwrap();
        let sent = s.for_web().await;
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].text, RENAMED);
        // Both projects see it in their activity, each new text once.
        let events = s.store.list_project_events(&s.web, 10).await.unwrap();
        let heard = events
            .iter()
            .filter(|e| e.kind == event_kinds::PROJECT_HEARD);
        assert_eq!(heard.count(), 2);
        assert_eq!(events[0].payload["from"], "billing-api");
        assert_eq!(events[0].payload["task"], "BIL-1");
        let told = s.store.list_task_events(&from).await.unwrap();
        let told = told.iter().filter(|e| e.kind == event_kinds::PROJECT_TOLD);
        assert_eq!(told.count(), 2);

        // What the user dismissed does not come back in the same words, and newer words do not hide that.
        s.store.dismiss_message(&sent[0].id).await.unwrap();
        leave(RENAMED).await.unwrap();
        assert_eq!(s.states().await, [MessageState::Dismissed]);
        leave("currency is gone too.").await.unwrap();
        assert_eq!(
            s.states().await,
            [MessageState::Dismissed, MessageState::Held]
        );
        s.store.take_back_messages(&from).await.unwrap();
        assert_eq!(s.states().await, [MessageState::Dismissed]);
    }

    #[tokio::test]
    async fn only_linked_projects_hear_something() {
        let s = Setup::linked().await;
        let mobile = project(&s.store, &s.workspace, "mobile").await;
        let (billing, web) = (
            s.task(&s.billing, "Page").await,
            s.task(&s.web, "Show").await,
        );
        let refused = s.store.leave_message(&billing, &mobile, RENAMED).await;
        let why = refused.unwrap_err().to_string();
        assert!(why.contains("billing-api has no link with mobile"), "{why}");
        assert!(s
            .store
            .leave_message(&billing, &s.billing, "x")
            .await
            .is_err());
        assert!(s.store.leave_message(&billing, &s.web, " ").await.is_err());
        // A link works in both directions.
        s.store
            .leave_message(&web, &s.billing, "We need a total.")
            .await
            .unwrap();

        let events = LinkDraft {
            from_id: s.web.clone(),
            to_id: s.billing.clone(),
            kind: LinkKind::Events,
            ..s.draft("invoice.seen")
        };
        s.store.create_link(events).await.unwrap();
        let links = s.store.linked_projects(&s.billing).await.unwrap();
        let shown = links
            .iter()
            .map(|l| (l.name.as_str(), l.title.as_str(), l.uses_this));
        let shown: Vec<_> = shown.collect();
        assert_eq!(
            shown,
            [
                ("web-app", "Invoices", true),
                ("web-app", "invoice.seen", false)
            ]
        );
        assert!(s.store.linked_projects(&mobile).await.unwrap().is_empty());

        // Messages go with their project.
        s.store.delete_project(&s.web).await.unwrap();
        assert!(s.store.messages_for(&s.billing).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn nobody_is_told_what_a_skipped_task_wrote() {
        let s = Setup::linked().await;
        let from = s.task(&s.billing, "Rename the amount").await;
        s.store.leave_message(&from, &s.web, RENAMED).await.unwrap();
        s.moves(&from, &[Skipped]).await;
        assert_eq!(s.states().await, [MessageState::Dismissed]);
    }
}
