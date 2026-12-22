/** Lines of a unified diff. The sign stays in the text, so colour is never the only cue. */
export function DiffView({ lines, label = "Diff" }: { lines: string[]; label?: string }) {
  return (
    <div className="diff" role="region" aria-label={label} tabIndex={0}>
      {lines.map((l, i) => (
        <div key={i} className={lineClass(l)}>
          {l || " "}
        </div>
      ))}
    </div>
  );
}

function lineClass(line: string): string | undefined {
  if (line.startsWith("+")) return "ad";
  if (line.startsWith("-")) return "de";
  if (line.startsWith("@")) return "hu";
  return undefined;
}
