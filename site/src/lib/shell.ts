/** A name as one word for a shell. One with other signs is put in quotes, so that the command does what it says. */
export const shellWord = (name: string): string =>
  /^[\w.+~-]+$/.test(name) ? name : `'${name.replaceAll("'", "'\\''")}'`;
