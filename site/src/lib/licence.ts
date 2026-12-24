/** The licences that Lodestone may get, by words that only their text has. */
const known: readonly (readonly [name: string, words: RegExp])[] = [
  ["Apache-2.0", /Apache License\s+Version 2\.0/],
  ["MIT", /Permission is hereby granted, free of charge, to any person obtaining a copy/],
  ["MPL-2.0", /Mozilla Public License,? Version 2\.0/i],
  ["AGPL-3.0", /GNU AFFERO GENERAL PUBLIC LICENSE\s+Version 3/],
  ["GPL-3.0", /GNU GENERAL PUBLIC LICENSE\s+Version 3/],
];

/**
 * The name of the licence, from the text of each `LICENSE` file. Null while there is no such file: what `Cargo.toml`
 * says is not decided yet.
 */
export function licenceName(texts: readonly string[]): string | null {
  if (texts.length === 0) return null;
  const names = texts.map((text) => {
    const found = known.find(([, words]) => words.test(text));
    if (!found) throw new Error("The LICENSE file is not known to the site. Add its name in site/src/lib/licence.ts.");
    return found[0];
  });
  return names.join(" or ");
}
