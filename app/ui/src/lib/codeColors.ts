/** What a piece of code is, as far as its colour says. */
export type Sort = "word" | "text" | "note" | "number" | null;

const WORDS = new Set(
  "abstract and as assert async await boolean break case catch char class const continue def default defer delete do double elif else end enum export extends extern false final finally float fn for from func function go goto if impl implements import in instanceof int interface internal is lambda let long loop match mod module mut namespace new nil none not null object of or override package pass private protected pub public raise readonly record ref return select self short static string struct super switch this throw throws trait true try type typeof undefined union unsafe use using val var virtual void where while with yield create table alter add drop insert into update set primary key references index".split(" "),
);

const PIECES = /(\/\/.*|\/\*.*?(?:\*\/|$)|<!--[^]*?(?:--!?>|$)|^\s*\*(?:\s.*|\/)?$|^\s*#(?!\[|include|define|if|endif).*|(?<=\s)#\s.*|--\s.*)|("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`(?:[^`\\]|\\.)*`)|(\b\d[\d_.]*(?:[a-zA-Z]\w*)?\b)|([A-Za-z_]\w*)/g;

/** Longer lines are shown without colours: they are data, and reading them would be slow. */
const LONG = 1000;

/** One line of code in pieces. It knows no language, only what most have in common, so it can be wrong. The text is always whole. */
export function pieces(line: string): { text: string; sort: Sort }[] {
  if (line.length > LONG) return [{ text: line, sort: null }];
  const all: { text: string; sort: Sort }[] = [];
  const put = (text: string, sort: Sort) => {
    const last = all.at(-1);
    if (last?.sort === sort) last.text += text;
    else if (text) all.push({ text, sort });
  };
  let at = 0;
  for (const m of line.matchAll(PIECES)) {
    put(line.slice(at, m.index), null);
    put(m[0], m[1] ? "note" : m[2] ? "text" : m[3] ? "number" : WORDS.has(m[0]) || (/^[A-Z]+$/.test(m[0]) && WORDS.has(m[0].toLowerCase())) ? "word" : null);
    at = m.index + m[0].length;
  }
  put(line.slice(at), null);
  return all;
}
