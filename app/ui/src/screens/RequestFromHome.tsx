import { useState } from "react";
import { useNavigate } from "react-router";
import type { ProjectSummary } from "@/bindings";
import { Button } from "@/components/Button";
import { Textarea } from "@/components/Field";
import { Section } from "@/components/Section";
import { Select } from "@/components/Select";

/** Begins a request from Home. The project's own box takes the words, with its branch and pictures, so nothing starts here. */
export function RequestFromHome({ projects }: { projects: ProjectSummary[] }) {
  const navigate = useNavigate();
  const newest = projects.toSorted((a, b) => (b.last_activity ?? 0) - (a.last_activity ?? 0))[0]?.project.id ?? "";
  const [chosen, setChosen] = useState<string | null>(null);
  const [text, setText] = useState("");
  const id = projects.some((p) => p.project.id === chosen) ? chosen! : newest;
  const isEmpty = !text.trim();
  const send = () => void navigate(`/p/${id}`, { state: { write: true, text } });
  return (
    <Section title="What do you want to do?">
      <form
        className="flex min-w-0 flex-col gap-2 py-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!isEmpty) send();
        }}
      >
        <Textarea aria-label="What do you want to do?" dir="auto" rows={2} value={text} onChange={(e) => setText(e.target.value)} placeholder="Merge main into this branch, tell me what changed, and test it" />
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Select aria-label="Project" value={id} onChange={setChosen} options={projects.map(({ project }) => ({ value: project.id, label: project.name }))} />
          <span className="min-w-0 flex-1 basis-60 text-xs text-fg2">{isEmpty ? "In your own words. You see the steps before anything starts." : "The project opens with your words. Nothing starts yet."}</span>
          <Button type="submit" disabled={isEmpty} why={isEmpty ? "Write what you want first" : undefined}>Go on</Button>
        </div>
      </form>
    </Section>
  );
}
