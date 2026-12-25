# Contributing

Thank you for looking at Lodestone. It is an alpha, so reports of what went wrong are the greatest help.

## Report a problem

Use the [form for problems](https://github.com/alishahidi/lodestone/issues/new/choose). In the app, "Alpha" beside the logo has a button that fills in the
version and your system. Leave out secrets and private code: issues are public.

For a question, use the [discussions](https://github.com/alishahidi/lodestone/discussions). For a security problem, see [SECURITY.md](SECURITY.md).

## Change something

1. For anything bigger than a small correction, open an issue first, so that nobody works for nothing.
2. Set up your computer as [getting started](docs/development/getting-started.md) says.
3. Read the [rules](docs/development/rules.md). The most important ones: never destroy a user's work, never loosen a test, and
   use invented names in examples.
4. Run every check in getting started.
5. Write commit messages as [Conventional Commits](https://www.conventionalcommits.org): `fix(guard): refuse a push in a subshell`.
6. When users notice the change, say so in `CHANGELOG.md` under `## [Unreleased]`, in words for them.
7. Open a pull request, and say what you tried yourself. Its title is a Conventional Commit too, because it becomes the commit.

GitHub then runs [every check](docs/development/automation.md) by itself. "All checks" must be green before a merge.

You may use AI tools. You answer for what you send: read it, run it, and understand it.

## Licence

What you contribute is under the [Apache License 2.0](LICENSE), as section 5 of the licence says.
