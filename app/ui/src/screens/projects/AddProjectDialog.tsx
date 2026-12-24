import { open as openFolder } from "@tauri-apps/plugin-dialog";
import { useId, useState, type FormEvent } from "react";
import { useNavigate } from "react-router";
import { toast } from "sonner";
import { Button } from "@/components/Button";
import { Dialog } from "@/components/Dialog";
import { Field, Input } from "@/components/Field";
import { Icon } from "@/components/Icon";
import { errorMessage } from "@/lib/errors";
import { MAX_NAME_LENGTH } from "@/lib/names";
import { folderName } from "@/lib/path";
import { useCreateProject } from "@/queries/hooks";

/** Adds a folder as a project and opens it. Mount it only while it is open, so it starts empty. */
export function AddProjectDialog({ workspaceId, onClose }: { workspaceId: string; onClose: () => void }) {
  const [rootPath, setRootPath] = useState("");
  const [name, setName] = useState("");
  const [stackHint, setStackHint] = useState("");
  const create = useCreateProject();
  const navigate = useNavigate();
  const formId = useId();

  async function chooseFolder() {
    try {
      const picked = await openFolder({ directory: true, multiple: false, title: "Choose the project folder" });
      if (typeof picked === "string") setRootPath(picked);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  }

  function submit(e: FormEvent) {
    e.preventDefault();
    create.mutate(
      { workspace_id: workspaceId, name, root_path: rootPath, stack_hint: stackHint },
      {
        onSuccess: (p) => {
          toast.success(`${p.name} added`);
          onClose();
          navigate(`/p/${p.id}`);
        },
      },
    );
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      busy={create.isPending}
      title="Add a project"
      description="Pick the folder Lodestone will work in. Adding it changes nothing on disk."
      footer={
        <>
          <Button variant="quiet" onClick={onClose} disabled={create.isPending}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" form={formId} busy={create.isPending} disabled={!rootPath.trim()} why={!rootPath.trim() && "Choose a folder first"}>
            Add project
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={submit}>
        <Field label="Folder" error={create.error ? errorMessage(create.error) : null}>
          {({ id, describedBy, invalid }) => (
            <div className="flex gap-2">
              <Input
                id={id}
                aria-describedby={describedBy}
                aria-invalid={invalid}
                value={rootPath}
                onChange={(e) => setRootPath(e.target.value)}
                placeholder="/home/you/code/acme/billing-api"
              />
              <Button onClick={chooseFolder}>
                <Icon name="folder" />
                Browse
              </Button>
            </div>
          )}
        </Field>
        <Field label="Name">
          {({ id }) => (
            <Input
              id={id}
              value={name}
              maxLength={MAX_NAME_LENGTH}
              onChange={(e) => setName(e.target.value)}
              placeholder={folderName(rootPath) || "The folder's name"}
            />
          )}
        </Field>
        <Field label="Stack (optional)">
          {({ id }) => (
            <Input
              id={id}
              value={stackHint}
              onChange={(e) => setStackHint(e.target.value)}
              placeholder="Java, Spring Boot"
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
