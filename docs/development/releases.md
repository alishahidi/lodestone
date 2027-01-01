# Releases

## Make one

Write what changed for users into `CHANGELOG.md` under `## [Unreleased]`, commit it, and run

```bash
bash scripts/release.sh 0.1.0-alpha.3
```

It gives that part of the changelog the version and the date, writes the version into `Cargo.toml` (the only place) and
`Cargo.lock`, and shows you the change. After your yes it commits, pushes a branch `release/<version>`, waits until CI is green there, and then pushes the same
commit to `main`, and the tag. When CI is red, `main` is as before.
A tag without the same version in `Cargo.toml` is refused.

`release.yml` does the rest, in about half an hour, and publishes only when everything went well:

- every check of CI, and the packages, built on the oldest system that they should work on;
- `scripts/try-release.sh` on Debian (`.deb`), Fedora (`.rpm`) and Arch (AppImage): install the release before, update,
  start the app on a virtual screen with a pretend Claude Code, remove it, and see that the data stayed;
- the signed origin of every file, and that a changed file is refused.

Then the website is built again from the tag, tells what this version does, and offers its files. So the page must be right
**before** the tag. A version with a `-` in it becomes a pre-release.

**The tag is the decision to publish.** When a step fails, nothing is public. Start the failed part again when it was only
unlucky (`gh run rerun <run> --failed`). Otherwise correct it and make the next version.

To try the packages without a release, start the workflow by hand: `gh workflow run release.yml --ref <branch>`. It publishes nothing.

No machine tries these: a real task with a signed-in Claude Code, and the menu entry and icon on a real desktop. Look at them
before a version without a `-`.

`bash scripts/package.sh` makes the same packages on your own computer, into `target/packages`.

The word after the `-` decides what the app says about itself: `0.2.0-beta.1` shows "Beta" beside the logo, and `0.2.0` shows
nothing.

## Versions of packages

`0.1.0` must replace `0.1.0-alpha.1` in an update. Debian and Fedora sort a `-` differently, so there the version is written with
`~`: `0.1.0~alpha.1`. The names of the files keep the `-`.

## The data of a user

- A new version copies the database before it changes it: `backups/before-update-<number>.db` in the data folder.
- An older version that finds newer data says so, changes nothing and does not open. So a user can go back to an older version only
  together with such a copy.
- Never change a file in `migrations/` that was in a release, not even a comment: its checksum is in every database.

## Take back a bad release

1. Delete the release and keep its tag: `gh release delete v0.1.0-alpha.3`. The files are gone for everybody at once, and
   `install.sh` and the website take the version before. Whoever has it keeps it. A release cannot be changed after it is public
   (GitHub calls that immutable), and its tag is never used again.
2. Write into the changelog what was wrong. When data can be lost, open an issue and pin it, so that people find it.
3. Correct the mistake and make the **next** version. Never move a tag and never change the files of a release: people compare
   the sums.
