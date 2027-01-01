import { open as openFolder } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { Field, Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { errorMessage } from "@/lib/errors";
import { markPage } from "@/lib/markPage";
import { useCreateFirstProject } from "@/queries/hooks";

/** The second step of the first start: a folder. It becomes a project, in a workspace that makes itself. */
export function FirstProject({ onDone, onImport, onBack }: {
  onDone: (project: Project) => void;
  onImport: () => void;
  onBack: () => void;
}) {
  const [folder, setFolder] = useState("");
  const create = useCreateFirstProject();
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);

  const choose = async () => {
    try {
      const picked = await openFolder({ directory: true, multiple: false, title: "Choose the project folder" });
      if (typeof picked === "string") setFolder(picked);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!folder.trim() || create.isPending) return;
    const isStill = markPage();
    create.mutate(folder, { onSuccess: (project) => void (isStill() && onDone(project)) });
  };

  return (
    <form className="flex min-w-0 flex-col gap-6" onSubmit={submit}>
      <div className="flex min-w-0 flex-col gap-2">
        <h1 ref={heading} tabIndex={-1} className="text-2xl font-bold">
          Choose a folder
        </h1>
        <p className="text-fg2">
          Lodestone will work on the project in it. Adding it changes nothing on disk. Then you write your first request.
        </p>
      </div>
      <Field label="Folder" error={create.error ? errorMessage(create.error) : null}>
        {({ id, describedBy, invalid }) => (
          <div className="flex gap-2">
            <Input
              id={id}
              aria-describedby={describedBy}
              aria-invalid={invalid}
              value={folder}
              onChange={(e) => setFolder(e.target.value)}
              placeholder="/home/you/code/acme/billing-api"
            />
            <Button onClick={() => void choose()}>
              <Icon name="folder" />
              Browse
            </Button>
          </div>
        )}
      </Field>
      <div className="flex min-w-0 flex-wrap items-center gap-2">
        <Button variant="quiet" onClick={onBack}>
          Back
        </Button>
        <Button variant="primary" type="submit" busy={create.isPending} disabled={!folder.trim()} why={!folder.trim() && "Choose a folder first"}>
          Add this project
        </Button>
        <Button variant="quiet" className="ml-auto" onClick={onImport}>
          Import a setup instead
        </Button>
      </div>
    </form>
  );
}
