import { execFile, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

const script = readFileSync(join(import.meta.dirname, "../../../install.sh"), "utf8");

const NAME = "Lodestone_9.0.0_amd64.AppImage";
const DEB = "Lodestone_9.0.0_amd64.deb";
const RPM = "Lodestone-9.0.0-1.x86_64.rpm";
const hasCommand = (name: string) => spawnSync("sh", ["-c", `command -v ${name}`]).status === 0;
const sumOf = (text: string) => createHash("sha256").update(text).digest("hex");

/** What the places of the real user look like. The tests must leave them alone. */
const realHome = () => {
  const data = join(homedir(), ".local/share");
  return ["lodestone", "applications/lodestone-appimage.desktop"].map((name) => existsSync(join(data, name)));
};

/** GitHub, as far as the script asks it. Each test decides what it gives. */
class Releases {
  files = new Map<string, string>();
  /** Whether the newest release is final. GitHub's "latest" knows only those. */
  isFinal = true;
  /** What GitHub answers instead of 200 or 404, such as 403 when it was asked too often. */
  status = 0;
  tag = "v9.0.0";
  address = "";
  #server: Server | undefined;

  async start(): Promise<void> {
    this.#server = createServer((request, response) => {
      const body = this.#answer(request.url ?? "");
      response.writeHead(this.status || (body === undefined ? 404 : 200)).end(body);
    });
    await new Promise<void>((done) => this.#server?.listen(0, "127.0.0.1", done));
    this.address = `http://127.0.0.1:${(this.#server.address() as AddressInfo).port}`;
  }

  stop(): void {
    this.#server?.close();
  }

  /** Publishes an app that says its name when it starts. */
  publish(name: string): void {
    const app = `#!/bin/sh\necho "app ${name} started with:$*"\n`;
    this.files = new Map([
      [NAME, app],
      [DEB, name],
      [RPM, name],
    ]);
    this.files.set("SHA256SUMS", [...this.files].map(([file, text]) => `${sumOf(text)}  ${file}\n`).join(""));
  }

  #answer(url: string): string | undefined {
    const release = (folder: string, names: string[]) => ({
      assets: names.map((name) => ({ browser_download_url: `${this.address}/${folder}/${this.tag}/${name}` })),
    });
    const newest = release("files", ["Lodestone_9.0.0_aarch64.AppImage", NAME, DEB, RPM, "SHA256SUMS"]);
    if (url === "/repos/acme/lodestone/releases/latest") return this.isFinal ? JSON.stringify(newest) : undefined;
    if (url.startsWith("/repos/acme/lodestone/releases?")) {
      const others = [
        release("windows", ["Lodestone.msi", "SHA256SUMS"]),
        newest,
        release("old", [NAME, "SHA256SUMS"]),
      ];
      return JSON.stringify(others);
    }
    return this.files.get(url.replace(`/files/${this.tag}/`, ""));
  }
}

const shells = [
  { shell: "dash", command: ["dash"] },
  { shell: "bash --posix", command: ["bash", "--posix"] },
].filter(({ command }) => hasCommand(command[0] ?? ""));

/** All that the script finds in its PATH, besides what a test adds. No test meets the real sudo or apt. */
const TOOLS =
  "bash cat chmod cp curl cut dash dirname getconf git grep head id mkdir mktemp mv rm rmdir sed sh sha256sum sort tail touch uname";

function toolsIn(folder: string, own: Record<string, string> = {}): string {
  mkdirSync(folder, { recursive: true });
  for (const name of TOOLS.split(" ")) {
    const path = spawnSync("sh", ["-c", `command -v ${name}`], { encoding: "utf8" }).stdout.trim();
    if (path) symlinkSync(path, join(folder, name));
  }
  for (const [name, text] of Object.entries(own)) {
    writeFileSync(join(folder, name), `#!/bin/sh\n${text}\n`, { mode: 0o755 });
  }
  return folder;
}

const releases = new Releases();
const before = realHome();
beforeAll(() => releases.start());
afterAll(() => {
  releases.stop();
});

it("is tried with a strict shell", () => {
  expect(shells.length).toBeGreaterThan(0);
});

it.runIf(hasCommand("shellcheck"))("has nothing that shellcheck warns about", () => {
  const { stdout } = spawnSync("shellcheck", ["-s", "sh", "-"], {
    input: script,
    encoding: "utf8",
  });
  expect(stdout).toBe("");
});

// One story for each shell: the tests of a story follow each other in the same temporary home.
describe.each(shells)("install.sh with $shell", ({ command }) => {
  const [program = "", ...options] = command;
  const folder = mkdtempSync(join(tmpdir(), "lodestone-install-"));
  const home = join(folder, "my home");
  const tools = toolsIn(join(folder, "tools"));
  const data = join(home, ".local/share");
  const app = join(data, "lodestone/start");

  const runText = async (text: string, args: string[] = [], env: Record<string, string> = {}) => {
    const file = join(folder, "install.sh");
    writeFileSync(file, text);
    return new Promise<{ code: number; said: string }>((done) => {
      const given = {
        PATH: tools,
        HOME: home,
        LODESTONE_REPO: "acme/lodestone",
        LODESTONE_API: releases.address,
        ...env,
      };
      execFile(program, [...options, file, ...args], { env: given }, (error, stdout, stderr) => {
        done({ code: error ? Number(error.code) : 0, said: stdout + stderr });
      });
    });
  };
  const run = (...args: string[]) => runText(script, args);
  const started = (...args: string[]) => spawnSync(app, args, { encoding: "utf8" }).stdout.trim();
  const files = () =>
    readdirSync(data, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile())
      .map((entry) => join(entry.parentPath, entry.name).slice(data.length + 1))
      .toSorted();

  beforeAll(() => {
    mkdirSync(join(data, "dev.lodestone.app"), { recursive: true });
    writeFileSync(join(data, "dev.lodestone.app/data"), "keep");
  });
  afterAll(() => {
    rmSync(folder, { recursive: true });
  });

  it("installs, and the app starts", async () => {
    releases.publish("one");
    const { code, said } = await run();
    expect(said).toContain("Lodestone 9.0.0 is installed.\nOpen it");
    expect(code).toBe(0);
    expect(started("a", "b")).toBe("app one started with:a b");
  });

  it("writes only what it says that it writes", () => {
    expect(files()).toEqual([
      "applications/lodestone-appimage.desktop",
      "dev.lodestone.app/data",
      "icons/hicolor/scalable/apps/lodestone-appimage.svg",
      "lodestone/Lodestone.AppImage",
      "lodestone/start",
    ]);
  });

  it.runIf(hasCommand("desktop-file-validate"))("writes a menu entry that is valid", () => {
    const entry = join(data, "applications/lodestone-appimage.desktop");
    expect(spawnSync("desktop-file-validate", [entry], { encoding: "utf8" }).stdout).toBe("");
  });

  it("says when there is nothing newer", async () => {
    expect((await run()).said).toContain("already have the newest");
  });

  it("updates", async () => {
    releases.publish("two");
    expect((await run()).said).toContain("is updated");
    expect(started()).toBe("app two started with:");
  });

  it("finds an early version while there is no final one, and says so", async () => {
    releases.isFinal = false;
    releases.publish("alpha");
    const { code, said } = await run();
    expect(said).toContain("This is an early version.");
    expect(code).toBe(0);
    expect(started()).toBe("app alpha started with:");
    releases.isFinal = true;
    releases.publish("two");
    expect((await run()).said).not.toContain("early version");
  });

  it("changes nothing when GitHub refuses to answer", async () => {
    releases.status = 403;
    const { code, said } = await run();
    releases.status = 0;
    expect(said).toContain("GitHub answered 403");
    expect(code).toBe(1);
    expect(started()).toBe("app two started with:");
  });

  it.each([
    [
      "the sum is wrong",
      "does not match its SHA-256 sum",
      () => releases.files.set("SHA256SUMS", `${"0".repeat(64)}  ${NAME}\n`),
    ],
    ["the file is cut off", "does not match its SHA-256 sum", () => releases.files.set(NAME, "#!/bin/sh")],
    ["the download breaks off", "broke off", () => releases.files.delete(NAME)],
    ["there are no sums", "checksums could not", () => releases.files.delete("SHA256SUMS")],
  ])("keeps the old app when %s", async (_, says, spoil) => {
    releases.publish("three");
    spoil();
    const { code, said } = await run();
    expect(said).toContain(says);
    expect(code).toBe(1);
    expect(started()).toBe("app two started with:");
    expect(readdirSync(join(data, "lodestone")).toSorted()).toEqual(["Lodestone.AppImage", "start"]);
  });

  it("does nothing when only a part of the script arrives", async () => {
    const whole = script;
    releases.publish("four");
    for (const share of [0.3, 0.6, 0.9, 0.99]) await runText(whole.slice(0, Math.floor(whole.length * share)));
    expect(started()).toBe("app two started with:");
  });

  it("removes what it wrote, and nothing else", async () => {
    writeFileSync(join(data, "applications/other.desktop"), "");
    expect((await run("--remove")).said).toContain("is removed");
    expect(files()).toEqual(["applications/other.desktop", "dev.lodestone.app/data"]);
    expect(readFileSync(join(data, "dev.lodestone.app/data"), "utf8")).toBe("keep");
    expect((await run("--remove")).said).toBe("There is nothing to remove.\n");
  });

  it("refuses what it does not know", async () => {
    expect((await run("--nope")).code).toBe(1);
  });

  it("installs nothing before there is a release", async () => {
    const { code, said } = await runText(script, [], { LODESTONE_REPO: "acme/other" });
    expect(said).toContain("GitHub answered 404. Nothing was installed.");
    expect(code).toBe(1);
  });
});

// What each package manager is asked to do is written down, and the version that it "installs" is the text of the package.
const systems = [
  {
    system: "apt",
    file: DEB,
    adds: "apt-get install -y",
    removes: "apt-get remove -y lodestone",
    own: {
      "apt-get": 'case "$1" in install) cat "$3" > "$STATE/version" ;; remove) rm "$STATE/version" ;; esac',
      "dpkg-query": '[ -e "$STATE/version" ] || exit 1; printf "installed "; cat "$STATE/version"',
    },
  },
  ...["dnf", "zypper"].map((name) => ({
    system: name,
    file: RPM,
    adds: name === "dnf" ? "dnf install -y" : "zypper --non-interactive install --allow-unsigned-rpm",
    removes:
      name === "dnf"
        ? "dnf remove -y --setopt=clean_requirements_on_remove=False lodestone"
        : "zypper --non-interactive remove lodestone",
    own: {
      [name]:
        'case "$*" in *remove*) rm "$STATE/version" ;; *) for last; do :; done; cat "$last" > "$STATE/version" ;; esac',
      rpm: '[ -e "$STATE/version" ] || { echo "package lodestone is not installed"; exit 1; }; cat "$STATE/version"',
    },
  })),
];

describe.each(systems)("install.sh on a system with $system", ({ file, adds, removes, own }) => {
  const folder = mkdtempSync(join(tmpdir(), "lodestone-package-"));
  const data = join(folder, "data");
  const sudo = 'echo "$*" >> "$STATE/asked"; exec "$@"';
  const tools = toolsIn(join(folder, "tools"), { ...own, sudo });
  const noSudo = toolsIn(join(folder, "no-sudo"), own);
  const appimage = join(data, "lodestone/Lodestone.AppImage");
  const run = (args: string[] = [], PATH = tools) =>
    new Promise<{ code: number; said: string; asked: string }>((done) => {
      rmSync(join(folder, "asked"), { force: true });
      const env = {
        PATH,
        HOME: folder,
        XDG_DATA_HOME: data,
        STATE: folder,
        LODESTONE_REPO: "acme/lodestone",
        LODESTONE_API: releases.address,
      };
      // As in the line that people copy: the script comes through standard input.
      const child = execFile("sh", ["-s", "--", ...args], { env }, (error, stdout, stderr) => {
        const asked = existsSync(join(folder, "asked")) ? readFileSync(join(folder, "asked"), "utf8") : "";
        done({ code: error ? Number(error.code) : 0, said: stdout + stderr, asked });
      });
      child.stdin?.end(script);
    });
  const publish = (version: string) => {
    releases.tag = `v${version}`;
    releases.publish(version.replace("-", "~"));
  };
  afterAll(() => {
    releases.tag = "v9.0.0";
    rmSync(folder, { recursive: true });
  });

  it("installs the package, and says before that it needs root", async () => {
    publish("9.0.0-alpha.1");
    const { code, said, asked } = await run();
    expect(said).toMatch(/SHA-256 sum is right[^]*sudo may ask[^]*Lodestone 9\.0\.0-alpha\.1 is installed/);
    expect(code).toBe(0);
    expect(asked).toContain(adds);
    expect(asked).toContain(file);
    expect(existsSync(appimage)).toBe(false);
  });

  it("asks for nothing when there is nothing newer", async () => {
    const { said, asked } = await run();
    expect(said).toContain("already have the newest");
    expect(asked).toBe("");
  });

  it("refuses a file with a wrong sum, without root", async () => {
    publish("9.0.0-alpha.2");
    releases.files.set(file, "something else");
    const { code, said, asked } = await run();
    expect(said).toContain("does not match its SHA-256 sum. The Lodestone that you have was not changed.");
    expect(code).toBe(1);
    expect(asked).toBe("");
  });

  it("updates an alpha to the final version, and never goes back", async () => {
    publish("9.0.0");
    expect((await run()).said).toContain("is updated to 9.0.0");
    publish("9.0.0-alpha.3");
    const { said, asked } = await run();
    expect(said).toContain("Nothing was changed.");
    expect(asked).toBe("");
  });

  it("changes to the AppImage when that is asked for, keeps to it, and never leaves two", async () => {
    publish("9.0.0");
    const { said, asked } = await run(["--appimage"]);
    expect(said).toContain("is installed");
    expect(asked).toBe(`${removes}\n`);
    expect(existsSync(appimage)).toBe(true);
    const again = await run();
    expect(again.said).toContain("already have the newest");
    expect(again.asked).toBe("");
    expect((await run(["--remove"])).asked).toBe("");
    expect(existsSync(appimage)).toBe(false);
  });

  it("takes the AppImage when there is no sudo", async () => {
    expect((await run([], noSudo)).said).toContain("There is no sudo here");
    expect(existsSync(appimage)).toBe(true);
    await run(["--remove"], noSudo);
  });

  it("removes the package, and says where the data stays", async () => {
    await run();
    mkdirSync(join(data, "dev.lodestone.app"), { recursive: true });
    const { said, asked } = await run(["--remove"]);
    expect(asked).toBe(`${removes}\n`);
    expect(said).toContain(`still in ${data}/dev.lodestone.app`);
    expect((await run(["--remove"])).said).toBe("There is nothing to remove.\n");
  });
});

it("leaves the home of the person who runs the tests alone", () => {
  expect(realHome()).toEqual(before);
});
