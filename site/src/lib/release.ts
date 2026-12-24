export type Format = "appimage" | "deb" | "rpm";

export interface ReleaseFile {
  url: string;
  name: string;
}

/** A published release that can be installed on Linux. */
export interface Release {
  version: string;
  /** What kind of early version it is, when GitHub marks it as a pre-release. Null for a final one. */
  early: "alpha" | "beta" | "pre-release" | null;
  files: Partial<Record<Format, ReleaseFile>>;
  /** Whether `install.sh` works with it on every system: all three files that name the processor, and `SHA256SUMS`. */
  canInstallByScript: boolean;
}

export interface GitHubOptions {
  /** `GITHUB_API_URL` in GitHub Actions. */
  api?: string | undefined;
  token?: string | undefined;
  /** How long to wait before each new try. */
  waits?: readonly number[];
}

const formats = ["appimage", "deb", "rpm"] as const;
const endings: Record<Format, RegExp> = { appimage: /\.AppImage$/, deb: /\.deb$/, rpm: /\.rpm$/ };
/** As `install.sh` looks for it. */
const usualProcessor = /amd64|x86_64/;
const otherProcessor = /aarch64|arm64|armv7|armhf|i[36]86/i;

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null;

/** The files that are there completely. GitHub also lists those whose upload is not finished. */
function filesOf(assets: unknown): ReleaseFile[] {
  if (!Array.isArray(assets)) throw new Error("GitHub gave a release without a list of files.");
  return assets.flatMap((asset: unknown) => {
    if (!isRecord(asset) || asset["state"] !== "uploaded") return [];
    const { name, browser_download_url: url } = asset;
    return typeof name === "string" && typeof url === "string" && url.startsWith("https://") ? [{ name, url }] : [];
  });
}

/** The file for the usual processor. One for another processor is never offered in its place. */
function fileFor(format: Format, files: readonly ReleaseFile[]): ReleaseFile | undefined {
  const fitting = files.filter(({ name }) => endings[format].test(name) && !otherProcessor.test(name));
  return fitting.find(({ name }) => usualProcessor.test(name)) ?? fitting[0];
}

const earlyKind = (tag: string) => (/-alpha\b/.test(tag) ? "alpha" : /-beta\b/.test(tag) ? "beta" : "pre-release");

/** Reads what GitHub says about a release. Null when it is a draft or has no file for Linux. */
export function readRelease(answer: unknown): Release | null {
  if (!isRecord(answer) || typeof answer["tag_name"] !== "string") {
    throw new Error("GitHub gave a release that cannot be read.");
  }
  if (answer["draft"] === true) return null;
  const all = filesOf(answer["assets"]);
  const files: Release["files"] = {};
  for (const format of formats) {
    const file = fileFor(format, all);
    if (file) files[format] = file;
  }
  if (Object.keys(files).length === 0) return null;
  const hasChecksums = all.some(({ name }) => name === "SHA256SUMS");
  return {
    version: answer["tag_name"].replace(/^v(?=\d)/, ""),
    early: answer["prerelease"] === true ? earlyKind(answer["tag_name"]) : null,
    files,
    canInstallByScript: hasChecksums && formats.every((format) => usualProcessor.test(files[format]?.name ?? "")),
  };
}

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

/**
 * Asks GitHub. Only 200 and 404 are answers. Everything else is an error that ends the build, so that a page that says
 * "in development" never takes the place of one with a release.
 */
async function ask(path: string, { api, token, waits = [1000, 4000] }: GitHubOptions): Promise<unknown> {
  const address = `${api ?? "https://api.github.com"}${path}`;
  const headers = {
    accept: "application/vnd.github+json",
    "user-agent": "site-build",
    ...(token ? { authorization: `Bearer ${token}` } : {}),
  };
  let problem = "";
  for (const wait of [0, ...waits]) {
    await pause(wait);
    try {
      const response = await fetch(address, { headers, signal: AbortSignal.timeout(15_000) });
      if (response.ok) return (await response.json()) as unknown;
      if (response.status === 404) return null;
      problem = `it answered ${response.status}`;
      if (response.status < 500 && response.status !== 429) break;
    } catch (error) {
      problem = error instanceof Error ? error.message : String(error);
    }
  }
  throw new Error(`GitHub could not be asked for ${path}: ${problem}. The site was not built.`);
}

/**
 * The newest final release, and while there is none, the newest pre-release. `install.sh` takes the same one. Null when
 * there is none for Linux.
 */
export async function newestRelease(repository: string, options: GitHubOptions = {}): Promise<Release | null> {
  // GitHub also answers 404 for a repository that it does not show. That is an error, and not "no release".
  if ((await ask(`/repos/${repository}`, options)) === null) {
    throw new Error(`GitHub does not show the repository ${repository}. The site was not built.`);
  }
  // GitHub's "latest" leaves out pre-releases.
  const latest = await ask(`/repos/${repository}/releases/latest`, options);
  if (latest !== null) return readRelease(latest);
  const all = await ask(`/repos/${repository}/releases?per_page=30`, options);
  if (!Array.isArray(all)) throw new Error("GitHub gave a list of releases that cannot be read.");
  for (const answer of all) {
    const release = readRelease(answer);
    if (release) return release;
  }
  return null;
}
