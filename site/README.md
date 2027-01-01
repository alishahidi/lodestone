# The Lodestone website

One page, built with [Astro](https://astro.build) and made for GitHub Pages. It is a project of its own: it has its own
packages, and nothing here changes how the app is installed or built.

## Run

```bash
cd site
pnpm install
pnpm dev                 # while you work on it: http://localhost:4321
pnpm preview             # the built page as it is now: http://localhost:4321
pnpm preview:release     # as it looks after a release, with invented files: http://localhost:4322
```

The preview works only on this computer, says that it is one, and is never published.

## Check (all must pass before a commit)

```bash
pnpm format:check && pnpm lint && pnpm check
pnpm test                # units, everything taken from the app, and install.sh in a temporary home
pnpm browser:install     # once: Chromium and Firefox, inside node_modules
pnpm test:browser        # every state of the page in a real browser, at four widths
```

## Where things are

| Path                       | Holds                                                                                                |
| -------------------------- | ---------------------------------------------------------------------------------------------------- |
| `src/pages/`               | The page, `404`, `robots.txt` and `sitemap.xml`                                                      |
| `src/layouts/Base.astro`   | The head: titles, addresses, pictures for shared links, data for search engines, order of the styles |
| `src/components/sections/` | One file for each section, with its texts and styles                                                 |
| `src/components/app/`      | The pieces of the app that the examples are made of                                                  |
| `src/components/ui/`       | Logo, icons, commands, menu, footer                                                                  |
| `src/content/`             | What repeats or decides something: features, questions, what is supported, facts, titles, settings   |
| `src/scripts/`             | The examples, the iron filings and the menu. Without them the page still shows everything            |
| `src/lib/`                 | What the build finds out: the address, the newest release, the licence                               |
| `tests/`                   | `unit`, `sync` (the page against the app), `install`, `browser`                                      |

## How it stays in step

**With the app.** The page borrows words, colours, signs and facts from the app. The colours of the examples and the
movement of the logo are read from the app's own files. The rest is written down with its source, and `tests/sync` looks
each one up:

| What                         | Written in                        | Compared with                                      |
| ---------------------------- | --------------------------------- | -------------------------------------------------- |
| Words of buttons and signs   | `src/components/app/words.ts`     | the file of the app that is named beside each word |
| Numbers, versions, languages | `src/content/facts.ts`            | the same                                           |
| The drawn signs              | `src/components/app/Status.astro` | `app/ui/src/styles/components.css`                 |

When a test fails, it names the word and both files. To see what a change in another copy of the app would do:
`LODESTONE_SOURCE=/path/to/copy pnpm test`.

What the tests cannot see is whether a sentence is still true. Who changes a feature that the page explains changes the
page in the same commit.

**With the releases.** Each build asks GitHub for the newest final release, or the newest early one while none is final,
and writes only what is true then: "in development" without a release, else its version, the word "alpha" or "beta" for an
early one, and its files for Linux. `install.sh`, which
stands at the root of the repository and is tested here, is offered only when the release has all three files and `SHA256SUMS`. When GitHub cannot be asked, the build fails and the old page stays.

**With the licence.** It is named as soon as a `LICENSE` file is in the repository.

**By hand:** `packagesBringCommand` in `src/content/settings.ts` says that `.deb` and `.rpm` bring the command `lodestone`.

## On the day of the release

`.github/workflows/site.yml` checks the site with every change. It runs on `main`, publishes only after step 4, and takes
the page from the tag of the newest release: what is on `main` may tell of an app that nobody can download yet. So a change of the
page is public with the next release.

1. Put the code on GitHub.
2. _Settings, Pages, Source:_ choose "GitHub Actions".
3. Only for a domain of your own: enter it in _Settings, Pages_, and set the DNS records that GitHub shows. The build
   finds the address by itself.
4. _Settings, Secrets and variables, Actions, Variables:_ add `SITE_LIVE` with the value `true`. Then start the workflow
   "Site" once by hand on `main`, under _Actions_.
5. Publish the release. The site is then built again by itself.
6. In [Google Search Console](https://search.google.com/search-console), add the address and send in `sitemap.xml`. This
   matters most without a domain of your own: search engines read `robots.txt` only at the root of an address, so at
   `name.github.io/repository/` they do not see ours and cannot find the sitemap by it.

### After that

`.github/workflows/published.yml` starts the site again when a release is published, taken back or deleted. The page needs these
files in it: the AppImage, `.deb` and `.rpm` (with `amd64` or `x86_64` in their names, or `install.sh` does not find them), and
`SHA256SUMS`. `scripts/package.sh` makes them.

The site is also built once a day. GitHub stops such daily runs after 60 days without a change in the repository.
