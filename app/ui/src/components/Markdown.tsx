import { useMemo } from "react";
import { cn } from "@/lib/cn";
import { parseInline, parseLinks, parseMarkdown, type Block } from "@/lib/markdown";
import { openLink } from "@/queries/links";

/** A text in which the addresses of web pages can be clicked. Nothing opens by itself. */
export function Linked({ text }: { text: string }) {
  return parseLinks(text).map((span, i) =>
    span.kind === "link" ? (
      <button key={i} type="button" dir="ltr" className="lk inline text-left [overflow-wrap:anywhere]" title="Opens in your browser" onClick={() => void openLink(span.text)}>
        {span.text}
      </button>
    ) : (
      span.text
    ),
  );
}

/** One line with its code, bold and italic parts. With `links`, addresses can be clicked; not inside a link or a button. */
export function MarkdownLine({ text, links = false }: { text: string; links?: boolean }) {
  return parseInline(text).map((span, i) => {
    if (span.kind === "code") return <code key={i} dir="ltr" className="rounded-sm bg-sunk px-1">{span.text}</code>;
    if (span.kind === "bold") return <b key={i}><MarkdownLine text={span.text} links={links} /></b>;
    if (span.kind === "italic") return <i key={i}>{span.text}</i>;
    return <span key={i}>{links ? <Linked text={span.text} /> : span.text}</span>;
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
          <MarkdownLine links text={block.text} />
        </p>
      );
    case "code":
      return <pre dir="ltr" className="code">{block.text}</pre>;
    case "list":
      return (
        <ul dir="auto" className="flex flex-col gap-2">
          {block.items.map((item, i) => (
            <li key={i} className="flex gap-2" style={{ marginInlineStart: item.depth * 16 }}>
              <span aria-hidden={item.marker === null} className="shrink-0 text-fg3">
                {item.marker === null ? "-" : `${item.marker}.`}
              </span>
              <span className="min-w-0">
                <MarkdownLine links text={item.text} />
              </span>
            </li>
          ))}
        </ul>
      );
    case "table":
      return (
        <div className="overflow-x-auto">
          <table dir="auto" className="tbl text">
            <thead>
              <tr>
                {block.head.map((cell, i) => (
                  <th key={i} scope="col">
                    <MarkdownLine links text={cell} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, i) => (
                <tr key={i}>
                  {row.map((cell, k) => (
                    <td key={k}>
                      <MarkdownLine links text={cell} />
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

/** A Markdown document, to read. It never runs HTML or loads images, and a link opens only after a click. */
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
