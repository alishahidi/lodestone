// Writes the licences of everything that the packages contain: `node scripts/third-party.mjs [file]`.
// It reads what cargo and pnpm have already downloaded, and fails when something has no licence that we know.
import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = resolve(root, process.argv[2] ?? "target/THIRD-PARTY-LICENSES.txt");
const PROGRAMS = ["lodestone-app", "lodestone", "lodestone-hook", "lodestone-mcp-server"];
const FITS = /^(MIT|MIT-0|Apache-2\.0|0BSD|BSD-[23]-Clause|BSL-1\.0|CC0-1\.0|ISC|MPL-2\.0|OFL-1\.1|Unicode-3\.0|Unlicense|Zlib|Apache-2\.0 WITH LLVM-exception)$/;

const run = (program, args, cwd = root) =>
  JSON.parse(execFileSync(program, args, { cwd, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "inherit"] }));

/** The texts that a package brings: LICENSE, COPYING, NOTICE and the like. */
const textsIn = (folder) =>
  readdirSync(folder, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[sc]e|copying|notice|unlicense|copyright)/i.test(f.name))
    .map((f) => readFileSync(join(folder, f.name), "utf8").trim());

/** Every crate that ends in one of our programs on Linux, without those that only build or test. */
function crates() {
  const { packages, resolve: graph } = run("cargo", ["metadata", "--format-version=1", "--locked", "--filter-platform=x86_64-unknown-linux-gnu"]);
  const byId = new Map(packages.map((p) => [p.id, p]));
  const nodes = new Map(graph.nodes.map((n) => [n.id, n]));
  const found = new Set();
  const open = packages.filter((p) => PROGRAMS.includes(p.name)).map((p) => p.id);
  for (let id = open.pop(); id; id = open.pop()) {
    if (found.has(id)) continue;
    found.add(id);
    for (const dep of nodes.get(id).deps) if (dep.dep_kinds.some((k) => k.kind === null)) open.push(dep.pkg);
  }
  return [...found]
    .map((id) => byId.get(id))
    .filter((p) => p.source)
    .map((p) => ({ name: p.name, version: p.version, licence: p.license, from: p.repository ?? `https://crates.io/crates/${p.name}`, authors: p.authors, texts: textsIn(dirname(p.manifest_path)) }));
}

function scripts() {
  const all = run("pnpm", ["licenses", "list", "--prod", "--json"], join(root, "app/ui"));
  return Object.entries(all).flatMap(([licence, list]) =>
    list.map((p) => ({ name: p.name, version: p.versions.join(", "), licence, from: p.homepage ?? `https://www.npmjs.com/package/${p.name}`, texts: p.paths.flatMap(textsIn) })),
  );
}

const font = {
  name: "Fantasque Sans Mono",
  version: "1.8.0",
  licence: "OFL-1.1",
  from: "https://github.com/belluzj/fantasque-sans",
  texts: [readFileSync(join(root, "app/ui/src/assets/fonts/fantasque/LICENSE-OFL.txt"), "utf8").trim()],
};

const parts = [...crates(), ...scripts(), font].sort((a, b) => a.name.localeCompare(b.name));
const unclear = parts.filter(({ licence }) => {
  // One of several is enough when they are joined by "OR" (older crates write "/"); with "AND" each must fit.
  const fits = (text) => text.split(/ AND /).every((all) => all.replace(/[()]/g, "").split(/ OR |\s*\/\s*/).some((one) => FITS.test(one.trim())));
  return !licence || !fits(licence);
});
if (unclear.length) {
  console.error(`Look at the licence of: ${unclear.map((p) => `${p.name} (${p.licence})`).join(", ")}`);
  process.exit(1);
}

// Some crates name the MIT licence and bring no text. Then the usual text stands here, with their authors.
const mit = `Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom
the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES
OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;
for (const p of parts) {
  if (p.texts.length === 0 && p.licence === "MIT") p.texts = [`Copyright (c) ${(p.authors ?? []).join(", ") || `the authors of ${p.name}`}\n\n${mit}`];
}
// The same text is printed once, with everybody who uses it.
const texts = new Map();
for (const p of parts) for (const text of new Set(p.texts)) texts.set(text, [...(texts.get(text) ?? []), p.name]);
const line = "=".repeat(80);
const out = [
  "Lodestone contains the following work of others. For parts under the Mozilla Public License 2.0, the source is at the\naddress beside the name; Lodestone uses it unchanged. SQLite is in the public domain.",
  parts.map((p) => `${p.name} ${p.version}: ${p.licence}\n  ${p.from}`).join("\n"),
  ...[...texts].map(([text, names]) => `${line}\n${[...new Set(names)].join(", ")}\n${line}\n\n${text}`),
].join("\n\n");
mkdirSync(dirname(target), { recursive: true });
writeFileSync(target, `${out}\n`);
console.log(`${parts.length} parts, ${texts.size} texts: ${target}`);
const silent = parts.filter((p) => p.texts.length === 0);
// The text of their licence is there with another part.
if (silent.length) console.log(`Without a text of their own: ${silent.map((p) => `${p.name} (${p.licence})`).join(", ")}`);
