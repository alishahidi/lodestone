/** The states that the site can be in. Each is built and served by itself, as it would stand on GitHub Pages. */
export interface State {
  address: string;
  env: Record<string, string>;
}

/** Stands in for the address of GitHub while the released state is built. */
export const GITHUB_PORT = 4330;
const github = `http://127.0.0.1:${GITHUB_PORT}`;

export const states = {
  /** No repository yet. */
  nothing: { address: "http://localhost:4331/", env: {} },
  /** A repository without a release, in its folder on github.io. */
  repository: {
    address: "http://localhost:4332/lodestone/",
    env: { GITHUB_REPOSITORY: "acme/empty", GITHUB_API_URL: github },
  },
  /** After a release, on a domain of its own. */
  released: {
    address: "http://localhost:4333/",
    env: { GITHUB_REPOSITORY: "acme/lodestone", GITHUB_API_URL: github, SITE_URL: "https://lodestone.example" },
  },
  /** After a release, in the folder of the repository, with only one file and no sums. */
  releasedSmall: {
    address: "http://localhost:4334/lodestone/",
    env: { GITHUB_REPOSITORY: "acme/small", GITHUB_API_URL: github, SITE_URL: "https://acme.github.io/lodestone" },
  },
  /** Only an alpha is released. */
  alpha: {
    address: "http://localhost:4336/lodestone/",
    env: { GITHUB_REPOSITORY: "acme/alpha", GITHUB_API_URL: github, SITE_URL: "https://acme.github.io/lodestone" },
  },
  /** What `pnpm preview:release` shows. */
  preview: { address: "http://localhost:4335/", env: { SITE_PREVIEW: "release" } },
} as const satisfies Record<string, State>;

export type StateName = keyof typeof states;

export const folderOf = (name: string): string => `.tested/${name}`;
