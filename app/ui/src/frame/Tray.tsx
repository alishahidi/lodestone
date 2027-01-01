import * as D from "@radix-ui/react-dialog";
import { useState } from "react";
import { Link } from "react-router";
import { Button } from "@/components/Button";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Icon } from "@/components/Icon";
import { Leaves } from "@/components/Moves";
import { StatusDot } from "@/components/Status";
import { readStoredList, writeStored } from "@/lib/storage";
import { useNow } from "@/lib/useNow";
import { useBudgetToday, useWorkNows, useWorkspaces } from "@/queries/hooks";
import { useOpenWalksOf } from "@/queries/walks";
import { budgetNotice, inOrder, noteOf, noticesOf, noticesOfWalks } from "./notices";

const READ_KEY = "lodestone.readNotices";

/** What happened in all workspaces: what waits for the user, and what was finished. The app remembers what was read. */
export function Tray({ workspaceId }: { workspaceId: string | null }) {
  const [open, setOpen] = useState(false);
  const [read, setRead] = useState(() => readStoredList(READ_KEY));
  const now = useNow();
  const found = useWorkspaces();
  const workspaces = found.data ?? [];
  const works = useWorkNows(workspaces.map((w) => w.id));
  const walks = useOpenWalksOf(workspaces.map((w) => w.id));
  const budget = useBudgetToday();
  const today = budget.data;
  const isReading = found.isPending || [...works, ...walks].some((w) => w.isPending);
  const failed = [...works, ...walks].find((w) => w.isError && !w.data);
  const nameOf = (i: number) => (workspaces.length > 1 ? (workspaces[i]?.name ?? null) : null);
  const notices = inOrder([
    ...budgetNotice(today, workspaceId, now),
    ...works.flatMap(({ data }, i) => (data ? noticesOf(data, nameOf(i)) : [])),
    ...walks.flatMap(({ data }, i) => (data ? noticesOfWalks(data, nameOf(i)) : [])),
  ]);
  const isNew = (id: string) => !read.includes(id);
  const news = notices.filter((n) => isNew(n.id));
  const fresh = news.length;
  const markRead = (ids: string[]) => {
    const all = [...new Set([...read, ...ids])];
    // Only what is still there is remembered, so the list does not grow for ever. What is not read yet may be there.
    const isWhole = Boolean(workspaceId && today && found.data) && [...works, ...walks].every((w) => w.data);
    const next = isWhole ? all.filter((id) => notices.some((n) => n.id === id)) : all;
    setRead(next);
    writeStored(READ_KEY, JSON.stringify(next));
  };
  return (
    // Not modal: the screen behind it can still be used, and a click there closes it.
    <D.Root open={open} onOpenChange={setOpen} modal={false}>
      <D.Trigger asChild>
        <Button variant="quiet" iconOnly className="relative" aria-label={fresh > 0 ? `Notifications, ${fresh} new` : "Notifications"} title="Notifications">
          <Icon name="bell" />
          {/* Finished work alone asks nothing of the user. */}
          {fresh > 0 && <StatusDot status={news.every((n) => n.status === "done") ? "done" : "needs_human"} className="absolute top-0.5 right-0.5 scale-75" />}
        </Button>
      </D.Trigger>
      <D.Portal container={document.querySelector<HTMLElement>(".app")}>
        <D.Content data-tray className="dlg fixed right-2 bottom-9 z-40 flex max-h-[calc(100vh-60px)] w-100 max-w-[calc(100vw-32px)] flex-col px-4 py-2 outline-none">
          <Leaves />
          <div className="flex min-h-8 shrink-0 items-center gap-2">
            <D.Title className="font-bold">Notifications</D.Title>
            <Button variant="quiet" className="ml-auto" aria-disabled={fresh === 0} onClick={() => fresh > 0 && markRead(notices.map((n) => n.id))}>
              Mark all read
            </Button>
          </div>
          <D.Description className="sr-only">What waits for you and what was finished, in all workspaces.</D.Description>
          {failed && <ErrorState title="Could not read everything" error={failed.error} onRetry={() => void failed.refetch()} />}
          {isReading && notices.length === 0 && <LoadingState as="list" label="Loading what happened" rows={2} />}
          {!failed && !isReading && notices.length === 0 && <p className="py-3 text-fg2">Questions, plans and finished tasks show up here.</p>}
          <ul className="scroll min-h-0 flex-1">
            {notices.map((n) => (
              <li key={n.id}>
                <Link
                  to={n.to}
                  className="li items-start! hover:bg-raise"
                  onClick={() => {
                    markRead([n.id]);
                    setOpen(false);
                  }}
                >
                  <StatusDot status={n.status} className="mt-1" />
                  <span className="min-w-0 flex-1">
                    <span className={isNew(n.id) ? "line-clamp-2 font-bold" : "line-clamp-2"} title={n.text}>
                      {isNew(n.id) && <span className="sr-only">New: </span>}
                      {n.text}
                    </span>
                    <span dir="auto" className="block truncate text-xs text-fg2" title={n.note}>
                      {noteOf(n, now)}
                    </span>
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        </D.Content>
      </D.Portal>
    </D.Root>
  );
}
