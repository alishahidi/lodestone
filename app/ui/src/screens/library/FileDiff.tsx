import type { UseQueryResult } from "@tanstack/react-query";
import type { LibraryFileState, LibraryFileTexts, ProjectLibraryState } from "@/bindings";
import { DiffView } from "@/components/DiffView";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { diffLines } from "@/lib/diff";
import { useLibraryFile } from "@/queries/library";

const linesOf = (text: string) => text.replace(/\n$/, "").split("\n");

/** What changes between two texts. `null` is a file that is not there. */
export function changesOf(before: string | null, after: string | null): string[] {
  if (before === null) return after === null ? [] : ["@@ new file @@", ...linesOf(after).map((l) => `+${l}`)];
  if (after === null) return ["@@ the file is removed @@", ...linesOf(before).map((l) => `-${l}`)];
  return diffLines(before, after);
}

/**
 * The change of one file: from what stands there to what applying makes of it, also with "replace", or from the library
 * to what somebody made of it by hand.
 */
export function FileDiff({ project, file, show }: {
  project: ProjectLibraryState;
  file: LibraryFileState;
  show: "apply" | "replace" | "by_hand";
}) {
  return <FileChanges texts={useLibraryFile(project, file.path)} file={file} show={show} />;
}

/** The change of one file, once its texts are read. */
export function FileChanges({ texts, file, show }: {
  texts: UseQueryResult<LibraryFileTexts>;
  file: LibraryFileState;
  show: "apply" | "replace" | "by_hand";
}) {
  if (texts.isError) {
    return <ErrorState title="Could not read the file" error={texts.error} onRetry={() => texts.refetch()} />;
  }
  if (!texts.data) return <LoadingState label={`Loading ${file.path}`} rows={6} />;
  const { before = null, after = null, library = null } = texts.data;
  const lines =
    show === "by_hand" ? changesOf(library, before) : changesOf(before, show === "replace" ? library : after);
  if (lines.length === 0) {
    const isMode = show === "apply" && file.changes;
    return (
      <p className="py-3 text-fg2">
        {isMode ? "Only how it ends its lines, or that it can be started as a program, changes in this file." : "Nothing changes in this file."}
      </p>
    );
  }
  return <DiffView lines={lines} label={`Changes in ${file.path}`} />;
}
