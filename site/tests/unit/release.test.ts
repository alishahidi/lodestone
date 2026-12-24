import { afterEach, describe, expect, it, vi } from "vitest";
import { newestRelease, readRelease } from "../../src/lib/release";

const file = (name: string, state = "uploaded") => ({
  name,
  state,
  browser_download_url: `https://files.example/${name}`,
});
const release = (names: string[], more = {}) => ({
  tag_name: "v1.2.3",
  assets: names.map((name) => file(name)),
  ...more,
});

describe("a release", () => {
  it("has its version without the v, and a file for each format", () => {
    const names = ["Lodestone_1.2.3_amd64.AppImage", "Lodestone_1.2.3_amd64.deb", "Lodestone-1.2.3-1.x86_64.rpm"];
    expect(readRelease(release([...names, "SHA256SUMS"]))).toEqual({
      version: "1.2.3",
      early: null,
      canInstallByScript: true,
      files: Object.fromEntries(
        ["appimage", "deb", "rpm"].map((format, i) => [
          format,
          { name: names[i], url: file(names[i] ?? "").browser_download_url },
        ]),
      ),
    });
  });

  it("takes the usual processor and never offers another one", () => {
    const both = readRelease(release(["a_aarch64.AppImage", "a_amd64.AppImage", "a_arm64.deb"]));
    expect(both?.files).toEqual({
      appimage: { name: "a_amd64.AppImage", url: "https://files.example/a_amd64.AppImage" },
    });
    expect(readRelease(release(["a_aarch64.AppImage"]))).toBeNull();
  });

  it("is none without a file for Linux, or as a draft", () => {
    expect(readRelease(release(["a.msi", "a.dmg"]))).toBeNull();
    expect(readRelease(release(["a.AppImage"], { draft: true }))).toBeNull();
  });

  it.each([
    ["v0.1.0-alpha.1", "alpha"],
    ["v0.1.0-beta.2", "beta"],
    ["v0.1.0-rc.1", "pre-release"],
  ])("says what kind of early version %s is", (tag_name, early) => {
    expect(readRelease(release(["a.AppImage"], { tag_name, prerelease: true }))).toMatchObject({ early });
    expect(readRelease(release(["a.AppImage"], { tag_name }))).toMatchObject({ early: null });
  });

  it.each([
    ["a_amd64.AppImage", true],
    ["a_x86_64.AppImage", true],
    ["a.AppImage", false],
    ["a_x64.AppImage", false],
  ])("offers the script only for a name that install.sh looks for: %s", (name, expected) => {
    const all = [name, "a_amd64.deb", "a.x86_64.rpm", "SHA256SUMS"];
    expect(readRelease(release(all))?.canInstallByScript).toBe(expected);
    for (const missing of all) {
      const rest = all.filter((other) => other !== missing);
      expect(readRelease(release(rest))?.canInstallByScript, missing).toBe(false);
    }
  });

  it("leaves out a file whose upload is not finished", () => {
    const answer = {
      tag_name: "1.0.0",
      assets: [
        ...["a_amd64.AppImage", "a_amd64.deb", "a.x86_64.rpm"].map((name) => file(name)),
        file("SHA256SUMS", "starter"),
      ],
    };
    expect(readRelease(answer)?.canInstallByScript).toBe(false);
  });

  it.each([null, "text", {}, { tag_name: "v1" }])("is an error when the answer is %j", (answer) => {
    expect(() => readRelease(answer)).toThrow("GitHub gave a release");
  });
});

describe("asking GitHub", () => {
  const answers = (...list: (Response | Error)[]) => {
    const ask = vi.fn(() => {
      const next = list.shift();
      if (!next) throw new Error("asked too often");
      return next instanceof Error ? Promise.reject(next) : Promise.resolve(next);
    });
    vi.stubGlobal("fetch", ask);
    return ask;
  };
  const json = (body: unknown) => Response.json(body);
  const status = (code: number) => new Response("", { status: code });
  const options = { waits: [0, 0] };
  afterEach(() => vi.unstubAllGlobals());

  it("finds the newest release", async () => {
    answers(json({}), json(release(["a.AppImage"])));
    await expect(newestRelease("acme/lodestone", options)).resolves.toMatchObject({ version: "1.2.3" });
  });

  it("finds the newest early version with files only while there is no final one", async () => {
    const early = (version: string, names: string[], more = {}) =>
      release(names, { tag_name: version, prerelease: true, ...more });
    const list = [
      early("v0.1.0-alpha.4", ["a.AppImage"], { draft: true }),
      early("v0.1.0-alpha.3", []),
      early("v0.1.0-alpha.2", ["a.AppImage"]),
      early("v0.1.0-alpha.1", ["a.AppImage"]),
    ];
    answers(json({}), status(404), json(list));
    const found = await newestRelease("acme/lodestone", options);
    expect(found).toMatchObject({ version: "0.1.0-alpha.2", early: "alpha" });
  });

  it("finds none when the repository has none", async () => {
    answers(json({}), status(404), json([]));
    await expect(newestRelease("acme/lodestone", options)).resolves.toBeNull();
  });

  it("tries again after a short problem", async () => {
    const ask = answers(new Error("no network"), status(502), json({}), status(404), json([]));
    await expect(newestRelease("acme/lodestone", options)).resolves.toBeNull();
    expect(ask).toHaveBeenCalledTimes(5);
  });

  it.each([
    ["GitHub is down", [status(500), status(500), status(500)]],
    ["there is no network", [new Error("no network"), new Error("no network"), new Error("no network")]],
    ["it asked too often", [status(403)]],
    ["the repository is not shown", [status(404)]],
    ["it does not give the list of early versions", [json({}), status(404), status(403)]],
  ])("ends the build when %s", async (_, list) => {
    answers(...list);
    await expect(newestRelease("acme/lodestone", options)).rejects.toThrow("The site was not built");
  });
});
