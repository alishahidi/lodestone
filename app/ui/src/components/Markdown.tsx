import { useMemo } from "react";
import { cn } from "@/lib/cn";
import { parseInline, parseMarkdown, type Block } from "@/lib/markdown";

/** One line with its code, bold and italic parts. */
export function MarkdownLine({ text }: { text: string }) {
  return parseInline(text).map((span, i) => {
    if (span.kind === "code") return <code key={i} className="rounded-sm bg-sunk px-1">{span.text}</code>;
    if (span.kind === "bold") return <b key={i}><MarkdownLine text={span.text} /></b>;
    if (span.kind === "italic") return <i key={i}>{span.text}</i>;
    return <span key={i}>{span.text}</span>;
  });
}

function Heading({ level, text }: { level: number; text: string }) {
  // One lower than written: the page has its own title.
  const Tag = level === 1 ? "h2" : level === 2 ? "h3" : "h4";
  const look = level === 1 ? "text-xl" : level === 2 ? "pt-2 text-base" : "pt-1";
  return (
    <Tag className={cn("font-bold", look)}>
      <MarkdownLine text={text} />
    </Tag>
  );
}

function Part({ block }: { block: Block }) {
  switch (block.kind) {
    case "heading":
      return <Heading level={block.level} text={block.text} />;
    case "paragraph":
      return (
        <p>
          <MarkdownLine text={block.text} />
        </p>
      );
    case "code":
      return <pre className="code">{block.text}</pre>;
    case "list":
      return (
        <ul className="flex flex-col gap-2">
          {block.items.map((item, i) => (
            <li key={i} className="flex gap-2" style={{ marginLeft: item.depth * 16 }}>
              <span aria-hidden={item.marker === null} className="shrink-0 text-fg3">
                {item.marker === null ? "-" : `${item.marker}.`}
              </span>
              <span className="min-w-0">
                <MarkdownLine text={item.text} />
              </span>
            </li>
          ))}
        </ul>
      );
    case "table":
      return (
        <div className="overflow-x-auto">
          <table className="tbl text">
            <thead>
              <tr>
                {block.head.map((cell, i) => (
                  <th key={i} scope="col">
                    <MarkdownLine text={cell} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, i) => (
                <tr key={i}>
                  {row.map((cell, k) => (
                    <td key={k}>
                      <MarkdownLine text={cell} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
  }
}

/** A Markdown document, to read. It never runs HTML, follows links or loads images. */
export function Markdown({ text }: { text: string }) {
  const blocks = useMemo(() => parseMarkdown(text), [text]);
  return (
    <article className="flex max-w-[640px] min-w-0 flex-col gap-2 [overflow-wrap:anywhere]">
      {blocks.map((block, i) => (
        <Part key={i} block={block} />
      ))}
    </article>
  );
}
