import { readFileSync } from "node:fs";
import { resolve } from "node:path";

/** The repository of the app. `LODESTONE_SOURCE` names another copy, to try what a change there does. */
export const appRoot = resolve(process.env["LODESTONE_SOURCE"] ?? new URL("../../..", import.meta.url).pathname);

const oneSpace = (text: string) => text.replaceAll(/\s+/g, " ");

/** A file of the app, or null when it is not there any more. */
export function appFile(file: string): string | null {
  try {
    return readFileSync(resolve(appRoot, file), "utf8");
  } catch {
    return null;
  }
}

/** A source without its comments: what they say is not on the screen. */
export const withoutComments = (source: string): string =>
  source.replaceAll(/(^|[\s{])\/\*[\s\S]*?\*\//g, "$1").replaceAll(/(^|\s)\/\/.*$/gm, "$1");

/** How often a source shows a word: as a whole text of an element, or as a whole string. Not as a part of a name. */
export function timesShown(source: string, word: string): number {
  const escaped = word.replaceAll(/[.*+?^${}()|[\]\\]/g, "\\$&");
  return oneSpace(source).match(new RegExp(`(["'\`>}]) ?${escaped} ?(?=["'\`<{])`, "g"))?.length ?? 0;
}

/** Whether a source has a piece of code, however its lines are broken. */
export const has = (source: string, code: string): boolean => oneSpace(source).includes(oneSpace(code));
