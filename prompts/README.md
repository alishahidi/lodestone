# Prompts

What Lodestone asks Claude Code. A word in double braces is filled in by Lodestone.

| File | Asks for | Placeholders |
| --- | --- | --- |
| `size.md` | How big a request is | `request` |
| `questions.md` | What must be known before planning | `request` |
| `documents.md` | The rules, the requirements and the architecture | `request`, `answers`, `documents` |
| `roadmap.md` | Milestones and tasks | `request`, `size`, `background` |
| `task.md` | One task of the plan | `rules`, `architecture`, `task`, `criteria`, `scope`, `files`, `dependencies`, `research`, `links`, `messages`, `map`, `checks` |
| `quick.md` | A small request, done at once without a plan and a review | `task`, `rules`, `links`, `messages`, `checks` |
| `retry.md` | The same task, after an attempt that was refused | `prompt`, `base`, `problems` |
| `review.md` | Whether a change meets its acceptance criteria | `task`, `criteria`, `links`, `messages`, `checks`, `change` |
| `purposes.md` | What files are for, one line each | `files` |
| `git_words.md` | The name of a branch, or the words of a pull request, by the rules of the user | `what`, `rules`, `work` |
| `watch.md` | Whether a session still works on its task | `task`, `criteria`, `scope`, `steps` |
| `inbox.md` | What to make of something that was dropped into the Inbox | `library`, `projects`, `material` |
| `align.md` | How to bring the library in line ("Align everything") | `library`, `projects` |
| `wish.md` | What to change in the library, after the user said it in their own words | `library`, `projects`, `material` |
| `changes.md` | One change in several projects: which of them change, one task for each, and the contract | `request`, `projects`, `links` |
| `revise.md` | The plan of `changes.md` again, after the user said what should be different | `prompt`, `plan`, `wish` |
| `research.md` | What a task tagged `research` has to find out | `rules`, `architecture`, `task`, `criteria`, `files`, `dependencies`, `research`, `links`, `map`, `problems` |
| `research_review.md` | Whether the result of that meets its acceptance criteria | `task`, `criteria`, `looked_at`, `result` |
| `design_review.md` | Whether the design of a change with the tag `ui` is good | `task`, `rules`, `scope`, `pictures`, `change` |
| `understand.md` | What a request asks for, as steps that Lodestone checks and shows | `request`, `correction`, `state` |
| `safety.md` | What a prepared merge changes, and what can go wrong with it | `request`, `merge`, `rules`, `change` |
| `answer.md` | An answer, a review or the cause of something, without a change | `task`, `rules`, `state` |
| `resolve.md` | What both sides of a merge wanted where they do not fit, and the lines to take | `ours`, `theirs`, `places` |
| `facts.md` | The rules for git in a project's own files, each with the line that says it | `files` |
| `lines.md` | Other lines for some that the user chose in a file | `wish`, `path`, `lines`, `file` |
| `notes.md` | Notes at the lines of a change that is not committed | `rules`, `links`, `change` |
| `correct.md` | A corrected answer, after a wrong one | `prompt`, `answer`, `problems` |

## Use your own

Copy a file and change it. Lodestone takes the first one it finds:

1. `.lodestone/prompts/` in the project (not for `inbox.md`, `align.md`, `wish.md`, `changes.md` and `revise.md`, which belong to no project)
2. `prompts/` in Lodestone's data folder, for every project
3. the built-in file from this folder

Every placeholder in the table must stay in the file. When one is missing or misspelled, Lodestone says so before the
run starts. The form of the answer is fixed and checked, whatever the prompt says.

## Is a new prompt better?

`node scripts/try-prompts.mjs` tries `understand.md` with ten invented messages, the old prompt against the new one, and says what was wrong, how many tokens
it took and how long. It uses your own Claude plan, so it only says what it would do until you add `--yes`. It never runs on GitHub.

26 December 2026, with Sonnet, ten messages twice each:

| Prompt | Right | Tokens in | Tokens out | Time for one |
| --- | --- | --- | --- | --- |
| of `0.1.0-alpha.6` | 12 of 20 | 133k | 8.0k | 4.2 s |
| new | 20 of 20 | 144k | 12.4k | 5.7 s |

All 8 mistakes of the old prompt are about documents and other projects, which it did not know yet. Both were right in the other 12. So the new one can do more, costs a
little more, and got nothing worse. Ten messages are few, and two of them stand almost word for word in the prompt.
