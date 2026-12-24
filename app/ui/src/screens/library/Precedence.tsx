import type { InstructionSource } from "@/bindings";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Section } from "@/components/Section";
import { SortableList } from "@/components/SortableList";
import { StatusDot } from "@/components/Status";
import { useLibraryOrder, useMoveSource } from "@/queries/library";

const sources: Record<InstructionSource, { name: string; about: string }> = {
  request: { name: "Your request", about: "What you ask for, and what you say to a session" },
  workspace_rules: { name: "Workspace rules", about: "Rules for every file, CLAUDE.md and AGENTS.md" },
  scoped_rules: { name: "Scoped rules", about: "Rules limited to certain paths" },
  module_conventions: { name: "Module conventions", about: "Patterns already in the files being edited" },
  best_practice: { name: "General best practice", about: "What the model would do on its own" },
  plugins: { name: "Installed plugins", about: "Instructions that arrive with a plugin" },
};

function Example({ order }: { order: InstructionSource[] }) {
  const rules = order.indexOf("workspace_rules") < order.indexOf("module_conventions");
  return (
    <Section title="With this order">
      <div className="flex min-w-0 flex-col gap-3 py-3">
        <p>
          A rule for every file says <b>use records for DTOs</b>.
        </p>
        <p>
          The file being edited already uses <b>classes with getters</b>.
        </p>
        <p className="flex min-w-0 items-start gap-2" aria-live="polite">
          <StatusDot status="done">result</StatusDot>
          <span>
            {rules
              ? "Workspace rules win: the agent writes a record."
              : "Module conventions win: the agent keeps the class with getters."}
          </span>
        </p>
        <p className="text-fg3">
          Lodestone writes this order into each project when you apply the library. Claude Code is told to follow it, but nothing
          forces it to.
        </p>
      </div>
    </Section>
  );
}

/** Which source of instructions wins when two disagree. */
export function Precedence({ workspaceId }: { workspaceId: string }) {
  const order = useLibraryOrder(workspaceId);
  const move = useMoveSource(workspaceId);
  if (order.isError && !order.data) {
    return <ErrorState title="Could not load the order" error={order.error} onRetry={() => order.refetch()} />;
  }
  if (!order.data) return <LoadingState as="list" label="Loading the order" rows={6} />;
  const list = order.data;
  return (
    <div className="cols grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)] max-[1000px]:grid-cols-1">
      <div className="flex min-w-0 flex-col gap-2">
        <p className="text-fg2">
          When two sources disagree, the higher one wins. Drag to reorder. Among rules of one sort, the higher priority wins.
        </p>
        <SortableList
          items={list}
          label="Sources, the strongest first"
          getId={(s) => s}
          getName={(s) => sources[s].name}
          onMove={move}
          renderItem={(source, describedBy) => {
            const at = list.indexOf(source);
            const { name, about } = sources[source];
            const step = (by: number, word: string, icon: "up" | "down") => {
              const isEnd = at + by < 0 || at + by >= list.length;
              return (
                <Button
                  variant="quiet"
                  iconOnly
                  // Not `disabled`: the row that arrives at an end keeps the keyboard.
                  aria-disabled={isEnd}
                  aria-label={`Move ${name} ${word}`}
                  aria-describedby={describedBy}
                  onClick={() => !isEnd && move(source, by)}
                >
                  <Icon name={icon} />
                </Button>
              );
            };
            return (
              <div className="li bg-bg">
                <Icon name="grip" className="text-fg3" />
                <b className="w-6">{at + 1}</b>
                <span className="min-w-0 flex-1">
                  <span dir="auto" className="block truncate">{name}</span>
                  <span dir="auto" className="block truncate text-xs text-fg3">{about}</span>
                </span>
                {step(-1, "up", "up")}
                {step(1, "down", "down")}
              </div>
            );
          }}
        />
      </div>
      <Example order={list} />
    </div>
  );
}
