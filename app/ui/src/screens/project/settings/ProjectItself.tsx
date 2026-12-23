import { useState } from "react";
import { useNavigate } from "react-router";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { Button } from "@/components/Button";
import { DeleteDialog } from "@/components/DeleteDialog";
import { Section } from "@/components/Section";
import { errorMessage } from "@/lib/errors";
import { useDeleteProject } from "@/queries/hooks";
import { EditProjectDialog } from "../EditProjectDialog";
import { SettingRow } from "./parts";

function DeleteProject({ project, onClose }: { project: Project; onClose: () => void }) {
  const del = useDeleteProject();
  const navigate = useNavigate();
  return (
    <DeleteDialog
      name={project.name}
      kind="project"
      busy={del.isPending}
      error={del.error ? errorMessage(del.error) : null}
      onClose={onClose}
      onConfirm={() =>
        del.mutate(
          { id: project.id, workspaceId: project.workspace_id },
          {
            onSuccess: () => {
              toast.success(`${project.name} deleted`);
              navigate(`/w/${project.workspace_id}`);
            },
          },
        )
      }
    >
      This removes its plans, tasks and history from Lodestone. <b>Files on disk are never touched</b>, and commits
      already made stay in your repository.
    </DeleteDialog>
  );
}

/** Its name, and its end. */
export function ProjectItself({ project }: { project: Project }) {
  const [open, setOpen] = useState<"edit" | "delete" | null>(null);
  const close = () => setOpen(null);
  return (
    <Section title="Project">
      <SettingRow label="Name, stack and task prefix" text={[project.name, project.stack_hint, project.key_prefix].filter(Boolean).join(", ")}>
        <Button onClick={() => setOpen("edit")}>Edit project</Button>
      </SettingRow>
      <SettingRow label="Delete" text="Lodestone forgets the project. Its files stay.">
        <Button variant="quietDanger" onClick={() => setOpen("delete")}>
          Delete project
        </Button>
      </SettingRow>
      {open === "edit" && <EditProjectDialog project={project} onClose={close} />}
      {open === "delete" && <DeleteProject project={project} onClose={close} />}
    </Section>
  );
}
