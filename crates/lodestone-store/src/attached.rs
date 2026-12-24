//! What the user attached to a request, and which tasks are told it.

use lodestone_domain::{AttachedFile, AttachedTo, Material, MaterialContent};
use sqlx::SqliteConnection;

use crate::{Store, StoreResult};

/// The three columns that say what a file is attached to.
type Place<'a> = [Option<&'a str>; 3];

fn place(to: &AttachedTo) -> Place<'_> {
    match to {
        AttachedTo::Project(id) => [Some(id), None, None],
        AttachedTo::Workspace(id) => [None, Some(id), None],
        AttachedTo::Change(id) => [None, None, Some(id)],
    }
}

fn material(name: String, media_type: Option<String>, content: Vec<u8>) -> Material {
    let content = match media_type {
        // Only text gets in without a type.
        None => MaterialContent::Text(String::from_utf8_lossy(&content).into_owned()),
        Some(media_type) => MaterialContent::File {
            media_type,
            bytes: content,
        },
    };
    Material { name, content }
}

impl Store {
    /// Attaches files to a request. One whose name is taken gets a number.
    pub async fn attach(&self, to: &AttachedTo, parts: &[Material]) -> StoreResult<()> {
        let [project, workspace, change] = place(to);
        let mut names: Vec<_> = self.attached(to).await?;
        let mut tx = self.begin_write().await?;
        for part in parts {
            let is_taken = |name: &str| names.iter().any(|f| f.name == name);
            let mut name = part.name.clone();
            let mut n = 2;
            while is_taken(&name) {
                name = format!("{} ({n})", part.name);
                n += 1;
            }
            let (media_type, content) = match &part.content {
                MaterialContent::Text(text) => (None, text.as_bytes()),
                MaterialContent::File { media_type, bytes } => (Some(media_type), &bytes[..]),
            };
            let done = sqlx::query!(
                "INSERT INTO attached_files (project_id, workspace_id, change_set_id, name, media_type, content)
                 VALUES (?, ?, ?, ?, ?, ?)",
                project,
                workspace,
                change,
                name,
                media_type,
                content
            )
            .execute(&mut *tx)
            .await?;
            names.push(AttachedFile {
                id: done.last_insert_rowid(),
                name,
                media_type: media_type.cloned(),
                bytes: 0,
            });
        }
        tx.commit().await?;
        Ok(())
    }

    /// What is attached to a request that is no task yet, in the order it was added.
    pub async fn attached(&self, to: &AttachedTo) -> StoreResult<Vec<AttachedFile>> {
        let [project, workspace, change] = place(to);
        let rows = sqlx::query_as!(
            AttachedFile,
            r#"SELECT id AS "id!", name, media_type, length(content) AS "bytes!: i64" FROM attached_files
               WHERE project_id IS ? AND workspace_id IS ? AND change_set_id IS ? AND given = 0 ORDER BY id"#,
            project,
            workspace,
            change
        );
        Ok(rows.fetch_all(&self.pool).await?)
    }

    /// The same with its content, to be read.
    pub async fn attached_material(&self, to: &AttachedTo) -> StoreResult<Vec<Material>> {
        let [project, workspace, change] = place(to);
        let rows = sqlx::query!(
            "SELECT name, media_type, content FROM attached_files
             WHERE project_id IS ? AND workspace_id IS ? AND change_set_id IS ? AND given = 0 ORDER BY id",
            project,
            workspace,
            change
        );
        let rows = rows.fetch_all(&self.pool).await?.into_iter();
        Ok(rows
            .map(|r| material(r.name, r.media_type, r.content))
            .collect())
    }

    /// What a task is told of the files of its request.
    pub async fn task_material(&self, task_id: &str) -> StoreResult<Vec<Material>> {
        let rows = sqlx::query!(
            "SELECT f.name, f.media_type, f.content FROM task_files t JOIN attached_files f ON f.id = t.file_id
             WHERE t.task_id = ? ORDER BY f.id",
            task_id
        );
        let rows = rows.fetch_all(&self.pool).await?.into_iter();
        Ok(rows
            .map(|r| material(r.name, r.media_type, r.content))
            .collect())
    }

    /// Takes a file away from a request that is no task yet.
    pub async fn detach(&self, id: i64) -> StoreResult<()> {
        sqlx::query!("DELETE FROM attached_files WHERE id = ? AND given = 0", id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// What was attached before a request for several projects was kept belongs to it from now on.
    pub async fn attach_to_change(&self, workspace_id: &str, change_id: &str) -> StoreResult<()> {
        sqlx::query!(
            "UPDATE attached_files SET workspace_id = NULL, change_set_id = ? WHERE workspace_id = ?",
            change_id,
            workspace_id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

/// Gives the files of a request to its tasks: each to those whose words name it, or to all when none does. The next
/// request begins without them.
pub(crate) async fn give_files(
    conn: &mut SqliteConnection,
    to: &AttachedTo,
    tasks: &[(String, String)],
) -> StoreResult<()> {
    let [project, workspace, change] = place(to);
    let files = sqlx::query!(
        r#"SELECT id AS "id!", name FROM attached_files
           WHERE project_id IS ? AND workspace_id IS ? AND change_set_id IS ? AND given = 0"#,
        project,
        workspace,
        change
    )
    .fetch_all(&mut *conn)
    .await?;
    for file in files {
        let names = |(_, words): &&(String, String)| words.contains(&file.name);
        let is_named = tasks.iter().any(|t| names(&t));
        for (task_id, _) in tasks.iter().filter(|t| !is_named || names(t)) {
            sqlx::query!(
                "INSERT INTO task_files (task_id, file_id) VALUES (?, ?)",
                task_id,
                file.id
            )
            .execute(&mut *conn)
            .await?;
        }
        sqlx::query!("UPDATE attached_files SET given = 1 WHERE id = ?", file.id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Gives the files of a task back to its request, before the task is deleted.
pub(crate) async fn take_files_back(conn: &mut SqliteConnection, task_id: &str) -> StoreResult<()> {
    sqlx::query!(
        "UPDATE attached_files SET given = 0 WHERE id IN (SELECT file_id FROM task_files WHERE task_id = ?)",
        task_id
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tests::seed_project;
    use crate::test_util::temp_store;
    use lodestone_domain::plan::{SizeAnswer, SizeEstimates};
    use lodestone_domain::{JobSize, TaskWay};

    #[tokio::test]
    async fn files_go_from_the_request_to_the_tasks_that_name_them() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let to = AttachedTo::Project(p.id.clone());
        let text = |name: &str| Material {
            name: name.into(),
            content: MaterialContent::Text("net, tax".into()),
        };
        let part = [text("a.csv"), text("a.csv"), text("b.txt")];
        store.attach(&to, &part).await.unwrap();
        let all = store.attached(&to).await.unwrap();
        let names: Vec<_> = all.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["a.csv", "a.csv (2)", "b.txt"]);
        assert_eq!(all[0].bytes, 8);
        store.detach(all[1].id).await.unwrap();

        let one = store.add_request(&p.id, "One", TaskWay::Quick).await;
        let one = one.unwrap();
        let told = store.task_material(&one.id).await.unwrap();
        assert_eq!(told, [text("a.csv"), text("b.txt")]);
        assert!(store.attached(&to).await.unwrap().is_empty());
        // It could not start, so the user still has what they attached.
        store.take_back_request(&one).await.unwrap();
        assert_eq!(store.attached(&to).await.unwrap().len(), 2);

        let two = store.add_request(&p.id, "Two", TaskWay::Quick).await;
        let three = store.add_request(&p.id, "Three", TaskWay::Quick).await;
        let tasks = [(two.unwrap().id, "Reads b.txt"), (three.unwrap().id, "-")];
        let tasks = tasks.map(|(id, words)| (id, words.to_owned()));
        store
            .attach(&to, &[text("b.txt"), text("c")])
            .await
            .unwrap();
        let mut tx = store.begin_write().await.unwrap();
        give_files(&mut tx, &to, &tasks).await.unwrap();
        tx.commit().await.unwrap();
        let told = store.task_material(&tasks[1].0).await.unwrap();
        assert_eq!(told, [text("c")]);
    }

    #[tokio::test]
    async fn a_quick_request_leaves_the_files_of_a_plan_that_is_being_made() {
        let (store, _dir) = temp_store().await;
        let p = seed_project(&store).await;
        let to = AttachedTo::Project(p.id.clone());
        let content = MaterialContent::Text("net, tax".into());
        let name = "a.csv".into();
        store
            .attach(&to, &[Material { name, content }])
            .await
            .unwrap();
        let answer = SizeAnswer {
            size: JobSize::Large,
            reasons: vec!["Many parts".into()],
            tags: vec![],
            token_estimates: SizeEstimates {
                small: 1,
                medium: 2,
                large: 3,
            },
        };
        store.save_plan_draft(&p.id, "Tax", &answer).await.unwrap();

        let quick = store.add_request(&p.id, "One", TaskWay::Quick).await;
        let told = store.task_material(&quick.unwrap().id).await.unwrap();
        assert_eq!(told.len(), 1);
        assert_eq!(store.attached(&to).await.unwrap().len(), 1);
    }
}
