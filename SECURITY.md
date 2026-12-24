# Security

## Report a problem in private

Use ["Report a vulnerability"](https://github.com/alishahidi/lodestone/security/advisories/new) on GitHub. Please do not open a public issue.
Say what you did, what happened, and which version you have. One person maintains Lodestone, so an answer can take some days.

## Which versions

While Lodestone is an alpha, only the newest version gets corrections.

## What counts

- A session of a task that does what the guard says it refuses, such as a push.
- A secret that ends in a log, the database, a pack or a context packet.
- A file outside a project that Lodestone changes, or work of a user that it destroys.
- A project, a pack or a git source that runs a program before the user agreed.

## What is known

The guard protects against accidents. It is not a sandbox: a program of the project, such as its tests, can do what any program
of the user can. See the [known limits](docs/product/known-limits.md).
