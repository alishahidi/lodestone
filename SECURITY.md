# Security

## Report a problem in private

Use ["Report a vulnerability"](https://github.com/alishahidi/lodestone/security/advisories/new) on GitHub. Please do not open a public issue.
Say what you did, what happened, and which version you have.

## What happens then

One person maintains Lodestone, so these are aims and not promises:

1. You get an answer within 7 days. When none comes, write into the same report again.
2. The vulnerability is corrected in the next version, and you are told when it is out.
3. Then it is disclosed in a security advisory on GitHub, with your name if you want that.

Please do not disclose it before the correction is out, or before 90 days are over, whichever comes first.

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
