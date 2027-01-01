/** Something that can be found by its words. */
export interface Findable {
  label: string;
  /** What it is, such as "task". It can be searched for too. */
  kind: string;
  /** What stands in it. It is found by that too, behind all that is called so. */
  words?: string;
}

/** Without capitals and accents, so that "resume" finds "Résumé". */
const plain = (text: string) => text.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();

/** How well a text fits: 0 when it starts with what was typed, 1 when a word of it does, 2 when it only contains it. */
function distance(label: string, needle: string): number {
  if (label.startsWith(needle)) return 0;
  return label.split(/[^\p{L}\p{N}]+/u).some((word) => word.startsWith(needle)) ? 1 : 2;
}

/** The items that have every word that was typed, the best first. Items that fit equally well keep their order. */
export function search<T extends Findable>(items: T[], typed: string): T[] {
  const needle = plain(typed).trim();
  if (!needle) return items;
  const words = needle.split(/\s+/);
  return items
    .map((item) => ({ item, label: plain(item.label), all: plain(`${item.label} ${item.kind}`) }))
    .flatMap(({ item, label, all }) => {
      if (words.every((w) => all.includes(w))) return [{ item, distance: Math.min(distance(label, needle), distance(label, words[0]!) + 0.5) }];
      if (!item.words) return [];
      const inside = `${all} ${plain(item.words)}`;
      return words.every((w) => inside.includes(w)) ? [{ item, distance: 3 }] : [];
    })
    .sort((a, b) => a.distance - b.distance)
    .map(({ item }) => item);
}
