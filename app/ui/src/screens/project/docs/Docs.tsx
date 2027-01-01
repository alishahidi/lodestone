import { useDeferredValue, useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { useSearchParams } from "react-router";
import { commands, type DocFile, type DocText, type Project } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { EmptyState, ErrorState, LoadingState, OldData } from "@/components/Feedback";
import { Input, Textarea } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { Panes } from "@/components/Panes";
import { Markdown } from "@/components/Markdown";
import { SectionEmpty } from "@/components/Section";
import { Segmented } from "@/components/Segmented";
import { SureButton } from "@/components/SureButton";
import { cn } from "@/lib/cn";
import { LAYOUTS, problemsOf, STYLE, toHtml } from "@/lib/docs";
import { errorMessage, isAppError } from "@/lib/errors";
import { formatRelative } from "@/lib/format";
import { editOf, useDocEdit } from "@/stores/docEdits";
import { useDoc, useDocs, useExportDoc, useSaveDoc } from "@/queries/docs";
import { NewDocs } from "./NewDocs";

const STYLE_START = "# Rules for documents\n\n- Write short sentences and simple words.\n- Begin with what the reader gets.\n- Show an example for each thing to do.\n";

/** The folder of a document, in words for those of Lodestone. */
function folderOf(path: string): string {
  if (path.startsWith(LAYOUTS)) return "Layouts and rules";
  if (path.startsWith(".lodestone/docs/research/")) return "Research";
  if (path.startsWith(".lodestone/docs/")) return "Plan";
  return path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "Top of the project";
}

function Tree({ files, open, onOpen }: { files: DocFile[]; open: string | null; onOpen: (path: string) => void }) {
  const folders = [...new Set(files.map((f) => folderOf(f.path)))];
  return (
    <div className="flex min-w-0 flex-col gap-4">
      {folders.map((folder) => (
        <div key={folder} className="min-w-0">
          <h2 className="px-2 pb-1 text-xs text-fg2 wrap-anywhere">{folder}</h2>
          <ul>
            {files.filter((f) => folderOf(f.path) === folder).map((f) => (
              <li key={f.path}>
                <button type="button" className={cn("li rowbtn w-full px-2 text-left", open === f.path && "on")} aria-current={open === f.path || undefined} title={f.path} onClick={() => onOpen(f.path)}>
                  <span dir="auto" className="min-w-0 flex-1 truncate">{f.title}</span>
                  {f.changed_at != null && <span className="shrink-0 text-xs text-fg3">{formatRelative(f.changed_at)}</span>}
                </button>
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  );
}

/** A copy of the document for paper. Only the print dialog shows it. */
function Paper({ text }: { text: string }) {
  return createPortal(<div className="paper" aria-hidden><Markdown text={text} /></div>, document.body);
}

/** One document: to read, to edit with its preview beside it, and to give away. */
function OpenDoc({ project, doc, files }: { project: Project; doc: DocText; files: DocFile[] }) {
  const [edit, setEdit] = useDocEdit(project.id, doc.path);
  const [mode, setMode] = useState<"read" | "edit">(edit ? "edit" : "read");
  const [prints, setPrints] = useState(0);
  const [printError, setPrintError] = useState<unknown>(null);
  const saving = useSaveDoc(project.id);
  const give = useExportDoc();
  const text = edit?.text ?? doc.text;
  const shown = useDeferredValue(text);
  const problems = useMemo(() => problemsOf(doc.path, shown, files), [doc.path, shown, files]);
  const isChanged = edit !== null && edit.text !== doc.text;
  const isOld = edit !== null && edit.stamp !== doc.stamp;
  const name = doc.path.split("/").at(-1) ?? "document.md";
  const keep = (stamp: string) => saving.mutate({ path: doc.path, text, stamp }, { onSuccess: (kept) => {
    // What was typed while it was saved is not in the file yet.
    const now = editOf(project.id, doc.path);
    setEdit(now && now.text !== text ? { ...now, stamp: kept.stamp } : null);
  } });
  useEffect(() => {
    // The paper is in the page now. It stays there, unseen: not every window says when its dialog is closed.
    if (prints > 0) commands.docPrint().catch(setPrintError);
  }, [prints]);
  return (
    <article className="flex min-w-0 flex-col gap-3" aria-label={doc.path}>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <span dir="ltr" className="path min-w-0 wrap-anywhere">{doc.path}</span>
        <CopyButton iconOnly text={doc.path} what="the path" />
        <span className="ml-auto flex flex-wrap items-center gap-2">
          <Segmented label="How it is shown" options={[{ value: "read", label: "Read" }, { value: "edit", label: "Edit" }]} value={mode} onChange={setMode} />
          <Button busy={give.isPending} onClick={() => give.mutate({ name, text })} title="Saves a copy in your folder for downloads.">Save as Markdown</Button>
          <Button busy={give.isPending} onClick={() => give.mutate({ name: name.replace(/\.md$/, ".html"), text: toHtml(name, text) })} title="Saves a copy in your folder for downloads.">Save as web page</Button>
          <Button title='Choose "Print to File" and PDF in the dialog.' onClick={() => (setPrintError(null), setPrints(prints + 1))}>PDF or print</Button>
        </span>
      </div>
      {printError !== null && <p role="alert" className="text-failed">{errorMessage(printError)}</p>}
      <p role="status" className="text-fg2 wrap-anywhere empty:hidden">{give.data && `Saved as ${give.data}`}</p>
      {give.error && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(give.error)}</p>}
      {problems.length > 0 && (
        <ul aria-label="Look at this" className="list-disc pl-5 text-human">{problems.map((p) => <li key={p} className="wrap-anywhere">{p}</li>)}</ul>
      )}
      {(isChanged || isOld) && (
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          {isOld ? (
            <>
              <p role="alert" className="text-human">Somebody changed this file since you began. Your words are still here.</p>
              <SureButton variant="default" sure="Save mine over it now" busy={saving.isPending} onConfirm={() => keep(doc.stamp)}>Save mine</SureButton>
              <Button onClick={() => setEdit(null)}>Take the new one</Button>
            </>
          ) : (
            <>
              <Button variant="primary" busy={saving.isPending} onClick={() => keep(edit?.stamp ?? doc.stamp)}>Save</Button>
              <SureButton sure="Drop your changes now" onConfirm={() => setEdit(null)}>Drop changes</SureButton>
            </>
          )}
        </div>
      )}
      {saving.error && !isOld && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(saving.error)}</p>}
      {mode === "edit" ? (
        <div className="grid min-w-0 gap-4 min-[1100px]:grid-cols-2">
          <Textarea aria-label={`Text of ${name}`} dir="auto" rows={24} className="min-h-96 font-mono" value={text} onChange={(e) => setEdit({ text: e.target.value, stamp: edit?.stamp ?? doc.stamp })} />
          <section aria-label="Preview" dir="auto" className="min-w-0"><Markdown text={shown} /></section>
        </div>
      ) : (
        <div dir="auto" className="min-w-0"><Markdown text={shown} /></div>
      )}
      {prints > 0 && <Paper text={text} />}
    </article>
  );
}

/** One document by its path. */
export function Reader({ project, path, files }: { project: Project; path: string; files: DocFile[] }) {
  const doc = useDoc(project.id, path);
  if (doc.isError && !doc.data) {
    if (isAppError(doc.error) && doc.error.code === "not_found") return <SectionEmpty>This document is not there any more.</SectionEmpty>;
    return <ErrorState title="Could not open this document" error={doc.error} onRetry={() => void doc.refetch()} />;
  }
  if (!doc.data) return <LoadingState as="text" label="Opening the document" rows={8} />;
  return <OpenDoc project={project} doc={doc.data} files={files} />;
}

/** Every document of the project as a place: found by its name, read, written by a layout, checked and given away. */
export function Docs({ project }: { project: Project }) {
  const docs = useDocs(project.id);
  const save = useSaveDoc(project.id);
  const [params, setParams] = useSearchParams();
  const [words, setWords] = useState("");
  const [isNew, setNew] = useState(false);
  const files = docs.data ?? [];
  const wanted = words.trim().toLowerCase();
  const found = files.filter((f) => `${f.title} ${f.path}`.toLowerCase().includes(wanted));
  // Something is open from the start, so that the page says at once what it is for.
  const chosen = params.get("doc");
  const path = chosen ?? files[0]?.path ?? null;
  const open = (to: string) => (setNew(false), setParams({ doc: to }));
  const hasRules = files.some((f) => f.path === STYLE);
  const writeRules = () => {
    const at = window.location.hash;
    // Who clicked elsewhere meanwhile stays there. The page can stand a moment longer than its address.
    save.mutate({ path: STYLE, text: STYLE_START, stamp: null }, { onSuccess: () => { if (window.location.hash === at) open(STYLE); } });
  };
  const left = (
    <>
      <div className="flex shrink-0 border-b border-line p-2"><Input type="search" aria-label="Find a document" placeholder="Find a document" value={words} onChange={(e) => setWords(e.target.value)} /></div>
      <div className="scroll flex-1 p-2">
        {!docs.data ? <LoadingState as="list" label="Loading the documents" rows={8} />
          : files.length === 0 ? <SectionEmpty>This project has no documents yet.</SectionEmpty>
          : found.length === 0 ? <SectionEmpty>No document has these words in its name.</SectionEmpty>
          : <Tree files={found} open={path} onOpen={open} />}
      </div>
    </>
  );
  const main = (
    <div className="scroll flex flex-1 flex-col gap-4 p-4">
      {save.error && <p role="alert" className="text-failed">{errorMessage(save.error)}</p>}
      <OldData title="Could not load them again" query={{ ...docs, isError: docs.isError && Boolean(docs.data) }} />
      {isNew && <NewDocs project={project} files={files} hasRules={hasRules} onMade={open} onClose={() => setNew(false)} />}
      {path ? <div className="max-w-[1100px] min-w-0"><Reader key={path} project={project} path={path} files={files} /></div>
        : docs.data && !isNew && <EmptyState text="No documents yet. Claude Code can write the first ones from your code." action={<Button variant="primary" onClick={() => setNew(true)}>New documents</Button>} />}
    </div>
  );
  return (
    <div className="place">
      <div className="placehead">
        <h1 className="shrink-0 font-bold">Documents</h1>
        <span dir="auto" className="min-w-0 truncate text-fg2">{project.name}</span>
        <span className="ml-auto flex shrink-0 flex-wrap justify-end gap-2">
          <Button busy={save.isPending} title="How documents of this project are written. Claude Code follows it." onClick={() => (hasRules ? open(STYLE) : writeRules())}>Rules for documents</Button>
          <Button variant="primary" aria-expanded={isNew} onClick={() => setNew(!isNew)}><Icon name="plus" />New documents</Button>
        </span>
      </div>
      {docs.isError && !docs.data ? (
        <div className="p-4"><ErrorState title="Could not load the documents" error={docs.error} onRetry={() => void docs.refetch()} /></div>
      ) : (
        <Panes name="docs" left={left} leftLabel="All documents" leftWidth={260} main={main} mainLabel="Document" isMainOpen={chosen !== null || isNew} onBack={() => (setNew(false), setParams({}))} />
      )}
    </div>
  );
}
