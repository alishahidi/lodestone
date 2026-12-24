import { packagesBringCommand } from "../content/settings";
import { licenceName } from "./licence";
import { readPlan } from "./plan";
import { newestRelease, type Release } from "./release";

/** Everything that differs from one build to the next. */
export interface Site {
  /** Where the page stands, with a slash at its end. */
  address: URL;
  isPreview: boolean;
  repository: string | null;
  /** The address of the repository. */
  github: string | null;
  licence: string | null;
  /** Null: the page says that Lodestone is in development. */
  release: Release | null;
  /** The address of `install.sh` in the repository, only when it works. The README gives the same one. */
  script: string | null;
  /** Whether the page shows `lodestone claude` and `lodestone open`. */
  showsCommand: boolean;
}

const invented = "https://github.example/files";
const inventedRelease: Release = {
  version: "0.0.0",
  early: null,
  canInstallByScript: true,
  files: {
    appimage: { name: "Lodestone_0.0.0_amd64.AppImage", url: `${invented}/Lodestone_0.0.0_amd64.AppImage` },
    deb: { name: "Lodestone_0.0.0_amd64.deb", url: `${invented}/Lodestone_0.0.0_amd64.deb` },
    rpm: { name: "Lodestone-0.0.0-1.x86_64.rpm", url: `${invented}/Lodestone-0.0.0-1.x86_64.rpm` },
  },
};

const scriptOf = (repository: string) => `https://raw.githubusercontent.com/${repository}/main/install.sh`;

const licences = import.meta.glob<string>("../../../LICEN[SC]E*", { eager: true, query: "?raw", import: "default" });

async function load(): Promise<Site> {
  const { address, isPreview, repository } = readPlan(process.env);
  const common = { address, isPreview, licence: licenceName(Object.values(licences)) };
  if (isPreview) {
    return {
      ...common,
      repository: "acme/lodestone",
      github: "https://github.example/acme/lodestone",
      release: inventedRelease,
      script: scriptOf("acme/lodestone"),
      showsCommand: packagesBringCommand,
    };
  }
  const release = repository
    ? await newestRelease(repository, { api: process.env["GITHUB_API_URL"], token: process.env["GITHUB_TOKEN"] })
    : null;
  return {
    ...common,
    repository,
    github: repository ? `${process.env["GITHUB_SERVER_URL"] ?? "https://github.com"}/${repository}` : null,
    release,
    script: repository && release?.canInstallByScript ? scriptOf(repository) : null,
    showsCommand: release === null || packagesBringCommand,
  };
}

export const site = await load();

/** The path of a file of the site, wherever the site stands. */
export const pathTo = (file: string) => site.address.pathname + file;
