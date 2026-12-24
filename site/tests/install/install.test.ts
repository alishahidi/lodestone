import { execFile, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { installScript } from "../../src/lib/installScript";

const NAME = "Lodestone_9.0.0_amd64.AppImage";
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
      ["SHA256SUMS", `${sumOf(app)}  ${NAME}\n`],
    ]);
  }

  #answer(url: string): string | undefined {
    const release = (folder: string, names: string[]) => ({
      assets: names.map((name) => ({ browser_download_url: `${this.address}/${folder}/${name}` })),
    });
    const newest = release("files", ["Lodestone_9.0.0_aarch64.AppImage", NAME, "SHA256SUMS"]);
    if (url === "/repos/acme/lodestone/releases/latest") return this.isFinal ? JSON.stringify(newest) : undefined;
    if (url.startsWith("/repos/acme/lodestone/releases?")) {
      const others = [
        release("windows", ["Lodestone.msi", "SHA256SUMS"]),
        newest,
        release("old", [NAME, "SHA256SUMS"]),
      ];
      return JSON.stringify(others);
    }
    return this.files.get(url.replace("/files/", ""));
  }
}

const shells = [
  { shell: "dash", command: ["dash"] },
  { shell: "bash --posix", command: ["bash", "--posix"] },
].filter(({ command }) => hasCommand(command[0] ?? ""));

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
    input: installScript("acme/lodestone"),
    encoding: "utf8",
  });
  expect(stdout).toBe("");
});

// One story for each shell: the tests of a story follow each other in the same temporary home.
describe.each(shells)("install.sh with $shell", ({ command }) => {
  const [program = "", ...options] = command;
  const folder = mkdtempSync(join(tmpdir(), "lodestone-install-"));
  const home = join(folder, "my home");
  const data = join(home, ".local/share");
  const app = join(data, "lodestone/start");

  const runText = async (text: string, args: string[] = [], env: Record<string, string> = {}) => {
    const script = join(folder, "install.sh");
    writeFileSync(script, text);
    return new Promise<{ code: number; said: string }>((done) => {
      const given = { PATH: process.env["PATH"], HOME: home, LODESTONE_API: releases.address, ...env };
      execFile(program, [...options, script, ...args], { env: given }, (error, stdout, stderr) => {
        done({ code: error ? Number(error.code) : 0, said: stdout + stderr });
      });
    });
  };
  const run = (...args: string[]) => runText(installScript("acme/lodestone"), args);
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
    expect(said).toContain("is installed. Open it");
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
    expect(said).toContain("This version is not final.");
    expect(code).toBe(0);
    expect(started()).toBe("app alpha started with:");
    releases.isFinal = true;
    releases.publish("two");
    expect((await run()).said).not.toContain("not final");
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
    const whole = installScript("acme/lodestone");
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

  it("installs nothing before there is a repository", async () => {
    expect((await runText(installScript(null))).said).toBe(
      "Error: Lodestone is not released yet. Nothing was installed.\n",
    );
  });
});

it("leaves the home of the person who runs the tests alone", () => {
  expect(realHome()).toEqual(before);
});
