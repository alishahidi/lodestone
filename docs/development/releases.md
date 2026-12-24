# Releases

## Make one

1. In one commit on `main`: write the version into `Cargo.toml` (`[workspace.package]`, the only place), run
   `cargo check` so that `Cargo.lock` follows, and give `CHANGELOG.md` a part `## [version] - date` and its link.
2. Wait until CI is green on `main`.
3. Tag that commit and push the tag: `git tag -a v0.1.0-alpha.2 -m "Lodestone 0.1.0-alpha.2"`, then
   `git push origin v0.1.0-alpha.2`. A tag without the same version in `Cargo.toml` is refused.
4. `release.yml` runs every check, builds the packages on the oldest system that they should work on, and makes a **draft**. A version with a
   `-` in it becomes a pre-release.
5. Download the draft and try it: install it, update from the version before, do a real task, remove it. Compare
   `sha256sum --check SHA256SUMS`, and `gh attestation verify <file> --repo alishahidi/lodestone`.
6. Publish the draft. The website is then built again by itself and offers the new files.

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

1. On its page on GitHub, choose "Edit", then "Convert to draft", or `gh release edit v0.1.0-alpha.2 --draft`. The files are
   gone for everybody at once, and `install.sh` and the website take the version before. Whoever has it keeps it.
2. Write into the changelog what was wrong. When data can be lost, open an issue and pin it, so that people find it.
3. Correct the mistake and make the **next** version. Never move a tag and never change the files of a release: people compare
   the sums.
