/** The address of a page, without what is chosen on it. */
const pageOf = (hash: string) => hash.split("?")[0];

/**
 * Remembers the page that the user is on, and later says whether they are still there. For work that opens another page when it ends:
 * who went elsewhere meanwhile stays there. Ask the address and not the component, because the old page can stand a moment longer.
 */
export function markPage(): () => boolean {
  const at = pageOf(window.location.hash);
  return () => pageOf(window.location.hash) === at;
}

/** The same, and who chose something else on the page counts as gone too. */
export function markPlace(): () => boolean {
  const at = window.location.hash;
  return () => window.location.hash === at;
}
