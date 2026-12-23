Plan this request for the project in the current folder. Do not build it and do not change anything.

<request>
{{request}}
</request>

The size of the request is `{{size}}`. A `small` plan has exactly 1 task, a `medium` plan has 3 to 8 tasks, and a
`large` plan has as many as it needs.

What is already decided:

<background>
{{background}}
</background>

Read the project first: its documentation, its layout, and the code the request touches. Plan with what is there, and
follow what is decided. The session that does a task gets the project's rules and architecture as well.

- A title is one line of at most 100 characters. A task's title becomes its commit message.
- Each task is done by a fresh session that sees only that task. Its description says everything that session needs.
- A task is one finished change that can be checked on its own. The project still works after every task.
- Tasks that can run at the same time do not edit the same files. When they must, one depends on the other.
- Every other task has a scope. The scope names the folders or files the task may edit, tests included. It never covers the whole project, `.git` or
  `.lodestone`.
- Acceptance criteria describe what can be seen or tested, not how the code looks.
- Acceptance criteria are judged by someone who reads the changed files and knows whether the project's usual build, tests
  and lint passed. Nothing else is run. So never ask for the result of another command, such as other build options, a
  build of the documentation, or a manual try. Ask for a test that shows it, or leave it out.
- Dependencies are ids of tasks in this plan, and never form a circle.
- A task's estimate counts everything its session reads and writes. A session has used about 20,000 tokens before it
  reads its first file.
- Give a task the tag `ui` when people see its work on a screen: it also gets a review of its design.
- Give a task the tag `research` only when something must be found out before others can be planned well or built, such as
  which library or service to use, or how one behaves in the version that is used. It changes no files: its scope is
  empty, and its result is a document that the tasks which depend on it are told. Its criteria name the questions that
  the document must answer. What a task can look up by itself in the code needs no research, and most plans have none.
- A milestone's estimate is the exact sum of its tasks, and the plan's estimate is the exact sum of its milestones.
