import { useId, useState } from "react";
import { useNavigate } from "react-router";
import { commands, type DocFile, type Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Input, Textarea } from "@/components/Field";
import { Section } from "@/components/Section";
import { Select } from "@/components/Select";
import { allLayouts, fileName, layouts, LAYOUTS, withTitle, writeRequest } from "@/lib/docs";
import { errorMessage } from "@/lib/errors";
import { plural } from "@/lib/format";
import { markPlace } from "@/lib/markPage";
import { taskPath } from "@/lib/tasks";
import { useSaveDoc } from "@/queries/docs";
import { useDoRequest } from "@/queries/hooks";
import { useTrustFirst } from "../plan/useTrustFirst";
import { useKeptText } from "@/stores/planning";

/** One or many new documents by one layout: empty ones to fill in, or written by Claude Code from the code. */
export function NewDocs({ project, files, hasRules, onMade, onClose }: { project: Project; files: DocFile[]; hasRules: boolean; onMade: (path: string) => void; onClose: () => void }) {
  const navigate = useNavigate();
  const all = allLayouts(files);
  const [layoutId, setLayoutId] = useState(all[0]!.id);
  const layout = all.find((l) => l.id === layoutId) ?? all[0]!;
  const builtIn = layouts.find((l) => l.id === layout.id);
  const [titles, setTitles] = useKeptText(project.id, "new documents");
  const [own, setFolder] = useState<string | null>(null);
  const [about, setAbout] = useKeptText(project.id, "about new documents");
  const [error, setError] = useState<unknown>(null);
  const [isMaking, setMaking] = useState(false);
  const saving = useSaveDoc(project.id);
  const run = useDoRequest(project.id);
  const { withTrust, dialog } = useTrustFirst(project);
  const folder = (own ?? builtIn?.folder ?? "docs").trim().replace(/^\/+|\/+$/g, "") || "docs";
  const names = [...new Set(titles.split("\n").map((t) => t.trim()).filter(Boolean))];
  const paths = names.map((n) => `${folder}/${fileName(n)}`);
  const taken = paths.filter((p, i) => files.some((f) => f.path === p) || paths.indexOf(p) !== i);
  const whyId = useId();
  const why = names.length === 0 ? "Write a title first" : taken.length > 0 ? `There is a document ${taken[0]} already` : undefined;
  const isBusy = isMaking || run.isPending;
  const text = async () => builtIn?.text ?? (await commands.docRead(project.id, layout.path ?? "")).text;
  const forget = () => (setTitles(""), setAbout(""));
  const make = async () => {
    const isStill = markPlace();
    setError(null);
    setMaking(true);
    try {
      const parts = await text();
      for (const [i, name] of names.entries()) await saving.mutateAsync({ path: paths[i]!, text: withTitle(parts, name), stamp: null });
      forget();
      if (isStill()) onMade(paths[0]!);
    } catch (e) {
      setError(e);
    } finally {
      setMaking(false);
    }
  };
  const takeLayout = ({ id, text }: { id: string; text: string }) => {
    const isStill = markPlace();
    saving.mutate({ path: `${LAYOUTS}${id}.md`, text, stamp: null }, { onSuccess: (doc) => void (isStill() && onMade(doc.path)), onError: setError });
  };
  const write = () =>
    withTrust(async () => {
      const isStill = markPlace();
      setError(null);
      try {
        const request = writeRequest({ titles: names, folder, layout: await text(), about, hasRules });
        run.mutate({ request, typed: request, way: "normal" }, { onSuccess: (task) => (forget(), isStill() && navigate(taskPath(task))), onError: setError });
      } catch (e) {
        setError(e);
      }
    });
  return (
    <Section title="New documents" action={<Button variant="quiet" onClick={onClose}>Close</Button>}>
      <div className="flex max-w-[720px] min-w-0 flex-col gap-4 py-3">
        <Field label="Layout" hint={layout.what}>
          {({ id }) => <Select id={id} value={layout.id} onChange={setLayoutId} options={all.map((l) => ({ value: l.id, label: l.name }))} />}
        </Field>
        {builtIn && (
          <Button variant="quiet" className="self-start" busy={saving.isPending} onClick={() => takeLayout(builtIn)}>
            Make this layout your own
          </Button>
        )}
        <Field label="Titles" hint="One title on each line. Each becomes a document of its own.">
          {({ id, describedBy }) => <Textarea id={id} aria-describedby={describedBy} dir="auto" rows={3} value={titles} onChange={(e) => setTitles(e.target.value)} placeholder={"How to pay an invoice\nHow to give money back"} />}
        </Field>
        <Field label="Folder">{({ id }) => <Input id={id} dir="ltr" value={own ?? builtIn?.folder ?? "docs"} onChange={(e) => setFolder(e.target.value)} />}</Field>
        <Field label="What should Claude Code know?" hint="Only for documents that Claude Code writes. It looks at the code by itself.">
          {({ id, describedBy }) => <Textarea id={id} aria-describedby={describedBy} dir="auto" rows={2} value={about} onChange={(e) => setAbout(e.target.value)} />}
        </Field>
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Button variant="primary" busy={isBusy} disabled={Boolean(why)} aria-describedby={whyId} onClick={() => void write()}>Let Claude Code write {names.length > 1 ? "them" : "it"}</Button>
          <Button busy={isBusy} disabled={Boolean(why)} aria-describedby={whyId} onClick={() => void make()}>{names.length > 1 ? `Make ${plural(names.length, "empty document")}` : "Make it empty"}</Button>
          <span id={whyId} className="text-xs text-fg2">{why ? `${why}.` : "Claude Code writes them as one task, with a review."}</span>
        </div>
        {error !== null && <p role="alert" className="text-failed wrap-anywhere">{errorMessage(error)}</p>}
        {dialog}
      </div>
    </Section>
  );
}
