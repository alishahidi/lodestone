import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { folderOf, GITHUB_PORT, states, type State } from "./states.ts";

const file = (name: string) => ({
  name,
  state: "uploaded",
  browser_download_url: `https://files.example/${name}`,
});
const releases: Record<string, string[] | null> = {
  "acme/empty": null,
  "acme/alpha": null,
  "acme/lodestone": [
    "Lodestone_1.2.0_amd64.AppImage",
    "Lodestone_1.2.0_amd64.deb",
    "Lodestone-1.2.0-1.x86_64.rpm",
    "SHA256SUMS",
  ],
  "acme/small": ["Lodestone_1.2.0_amd64.deb"],
};

const github = createServer((request, response) => {
  if (request.url?.includes("/releases?")) {
    const names = [
      "Lodestone_0.1.0-alpha.1_amd64.AppImage",
      "Lodestone_0.1.0-alpha.1_amd64.deb",
      "Lodestone-0.1.0-alpha.1-1.x86_64.rpm",
      "SHA256SUMS",
    ];
    const alpha = { tag_name: "v0.1.0-alpha.1", prerelease: true, assets: names.map(file) };
    response.end(JSON.stringify(request.url.startsWith("/repos/acme/alpha/") ? [alpha] : []));
    return;
  }
  const [, repository = "", rest] = /^\/repos\/([^/]+\/[^/]+)(\/releases\/latest)?$/.exec(request.url ?? "") ?? [];
  const names = releases[repository];
  if (names === undefined || (rest && !names)) {
    response.writeHead(404).end("{}");
    return;
  }
  response.end(JSON.stringify(rest ? { tag_name: "v1.2.0", assets: names?.map(file) } : {}));
});

function build(name: string, { address, env }: State): Promise<void> {
  const own = { SITE_URL: address, ...env, SITE_OUT: `./${folderOf(name)}`, ASTRO_TELEMETRY_DISABLED: "1" };
  // What the computer or the workflow says about the real repository must not change a test.
  const clean = Object.fromEntries(Object.entries(process.env).filter(([key]) => !/^(GITHUB|SITE)_/.test(key)));
  return new Promise((done, fail) => {
    const child = spawn("node_modules/.bin/astro", ["build"], { env: { ...clean, ...own } });
    let said = "";
    child.stdout.on("data", (text) => (said += String(text)));
    child.stderr.on("data", (text) => (said += String(text)));
    child.on("close", (code) => {
      if (code === 0) {
        console.log(`built: ${name}`);
        done();
      } else fail(new Error(`The site cannot be built in the state "${name}".\n${said}`));
    });
  });
}

await new Promise<void>((done) => github.listen(GITHUB_PORT, "127.0.0.1", done));
try {
  await Promise.all(Object.entries(states).map(([name, state]) => build(name, state)));
} finally {
  github.close();
}
