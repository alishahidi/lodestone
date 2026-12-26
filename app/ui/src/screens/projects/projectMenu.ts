import { useNavigate } from "react-router";
import { toast } from "sonner";
import type { Project } from "@/bindings";
import { contextMenu } from "@/components/ContextMenu";
import { programs } from "@/components/OpenIn";
import { errorMessage } from "@/lib/errors";
import { useOpenFolder } from "@/queries/byHand";

/** Gives a row of a project its menu: what its header offers, without opening it first. */
export function useProjectMenu() {
  const navigate = useNavigate();
  const { mutate: open } = useOpenFolder();
  return ({ id, name, root_path }: Project) => {
    const copy = () => navigator.clipboard.writeText(root_path).then(() => toast.success("The path is copied."), () => toast.error("Could not copy the path."));
    return contextMenu(name, () => [
      { label: "Open", icon: "folder", onSelect: () => void navigate(`/p/${id}`) },
      { label: "Plan something", icon: "plus", onSelect: () => void navigate(`/p/${id}/plan`) },
      ...programs.map((p) => ({
        label: `Open folder ${p.label.toLowerCase()}`,
        onSelect: () => open({ of: { kind: "project", id }, with: p.with }, { onError: (e) => void toast.error(errorMessage(e)) }),
      })),
      { label: "Copy the path", icon: "copy", onSelect: () => void copy() },
      { label: "Settings", icon: "settings", onSelect: () => void navigate(`/p/${id}/settings`) },
    ]);
  };
}
