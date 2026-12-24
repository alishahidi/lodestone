/** What one build of the site is for: where the page will stand, and whether it is only a preview. */
export interface Plan {
  address: URL;
  /** `owner/name` on GitHub, or null while nobody said it. */
  repository: string | null;
  /** Shows the page as after a release, with invented files. */
  isPreview: boolean;
  outDir: string;
}

type Environment = Readonly<Record<string, string | undefined>>;

const LOCAL = "http://localhost:4321/";
const LOCAL_PREVIEW = "http://localhost:4322/";
const localNames = ["localhost", "127.0.0.1", "[::1]"];

/** The address with a slash at its end, so that names of files can follow it. */
function addressOf(text: string): URL {
  const url = new URL(text);
  url.search = "";
  url.hash = "";
  if (!url.pathname.endsWith("/")) url.pathname += "/";
  return url;
}

/** Where GitHub Pages puts the site of a repository that has no domain of its own. */
function usualAddress(repository: string): URL {
  const [owner = "", name = ""] = repository.toLowerCase().split("/");
  const host = `${owner}.github.io`;
  return addressOf(name === host ? `https://${host}/` : `https://${host}/${repository.split("/")[1] ?? ""}/`);
}

/**
 * Reads the plan from the variables of the build. Nobody fills them in by hand:
 * - `GITHUB_REPOSITORY` is always there in GitHub Actions
 * - `SITE_URL` is the output of `actions/configure-pages`
 * - `SITE_PREVIEW=release` is set by `pnpm preview:release`
 * - `SITE_OUT` is set by the tests, which build several kinds side by side
 */
export function readPlan(env: Environment): Plan {
  const isPreview = env["SITE_PREVIEW"] === "release";
  const repository = env["GITHUB_REPOSITORY"] ?? null;
  if (repository !== null && !/^[\w.-]+\/[\w.-]+$/.test(repository)) {
    throw new Error(`GITHUB_REPOSITORY must be owner/name, but it is "${repository}".`);
  }
  const given = env["SITE_URL"];
  const outDir = env["SITE_OUT"] ?? (isPreview ? "./dist-preview" : "./dist");

  if (isPreview) {
    const address = addressOf(given ?? LOCAL_PREVIEW);
    if (!localNames.includes(address.hostname)) {
      throw new Error("The preview shows invented files, so it is only built for this computer. Unset SITE_PREVIEW.");
    }
    return { address, repository, isPreview, outDir };
  }
  const address = given ? addressOf(given) : repository ? usualAddress(repository) : addressOf(LOCAL);
  return { address, repository, isPreview, outDir };
}
