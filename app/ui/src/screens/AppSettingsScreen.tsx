import { useState, type FormEvent, type ReactNode } from "react";
import { toast } from "sonner";
import type { AppSettings, OpenCommands, Theme, Updates } from "@/bindings";
import { Button } from "@/components/Button";
import { CopyButton } from "@/components/CopyButton";
import { ErrorState, LoadingState } from "@/components/Feedback";
import { Input, Switch } from "@/components/Field";
import { Section } from "@/components/Section";
import { Segmented, type Segment } from "@/components/Segmented";
import { reportAddress, reportFacts } from "@/lib/about";
import { errorMessage } from "@/lib/errors";
import { formatRelative } from "@/lib/format";
import { readMotion, setMotion, type MotionChoice } from "@/lib/motionChoice";
import { shortPath } from "@/lib/path";
import { readTextScale, setTextScale, type TextScale } from "@/lib/textScale";
import { showShortcuts } from "@/frame/shortcuts";
import { UpdateDialog } from "@/frame/Updates";
import { useAbout, useAppSettings, useHealth, useHomeDir, useSetClaudePath, useSetGoOnAfterLimit, useSetTheme } from "@/queries/hooks";
import { SettingsPlace, usePart } from "./settings/SettingsPlace";
import { useSetOpenWith } from "@/queries/byHand";
import { openLink } from "@/queries/links";
import { useNotificationSettings, useSetNotifications, useTryNotification } from "@/queries/notifications";
import { useCheckUpdates, useSetUpdates, useUpdates } from "@/queries/updates";

const themes: Segment<Theme>[] = [
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
  { value: "system", label: "System" },
];

/** One setting: its name and a hint on the left, the control on the right. */
function SettingRow({ label, hint, error, children }: { label: string; hint?: ReactNode; /** Why the last change was not kept. */ error?: unknown; children: ReactNode }) {
  return (
    <div className="li min-h-14 gap-6">
      <div className="min-w-0 flex-1">
        {label}
        {hint && <div className="text-xs text-fg3">{hint}</div>}
        {Boolean(error) && (
          <p role="alert" className="text-xs text-failed">
            {errorMessage(error)}
          </p>
        )}
      </div>
      <div className="flex w-80 shrink-0 items-center justify-end gap-2">{children}</div>
    </div>
  );
}

const motions: Segment<MotionChoice>[] = [
  { value: "system", label: "System" },
  { value: "full", label: "Full" },
  { value: "less", label: "Less" },
];

/** How much moves, on this computer. */
function Motion() {
  const [motion, choose] = useState(readMotion);
  return (
    <SettingRow label="Motion" hint="System follows your desktop. With Less nothing slides or turns, and what is working fades softly.">
      <Segmented
        label="Motion"
        options={motions}
        value={motion}
        onChange={(next) => {
          setMotion(next);
          choose(next);
        }}
      />
    </SettingRow>
  );
}

/** The path override. Empty means "find it automatically". */
function ClaudePath({ saved }: { saved: string }) {
  const [path, setPath] = useState(saved);
  const health = useHealth();
  const setClaudePath = useSetClaudePath();
  const claude = health.data?.claude;
  const busy = health.isFetching || setClaudePath.isPending;

  function check(e: FormEvent) {
    e.preventDefault();
    if (path.trim() === saved) void health.refetch();
    else setClaudePath.mutate(path.trim() || null);
  }

  function hint(): ReactNode {
    if (setClaudePath.error) return <span className="text-failed">{errorMessage(setClaudePath.error)}</span>;
    if (busy) return "Checking…";
    if (claude?.problem) return <span className="text-failed">{claude.problem.replaceAll("`", "")}</span>;
    if (!claude?.version) return "Leave it empty to find it automatically";
    return `${saved ? "Set by you" : "Found automatically"}, version ${claude.version}`;
  }

  return (
    <form onSubmit={check}>
      <SettingRow label="Path to claude" hint={<span role="status">{hint()}</span>}>
        <Input
          aria-label="Path to claude"
          value={path}
          onChange={(e) => setPath(e.target.value)}
          placeholder={(!saved && claude?.path) || "Find it automatically"}
        />
        <Button type="submit" busy={busy}>
          Check
        </Button>
      </SettingRow>
    </form>
  );
}

const sizes: Segment<TextScale>[] = [
  { value: "0.9", label: "Small" },
  { value: "1", label: "Normal" },
  { value: "1.15", label: "Large" },
  { value: "1.3", label: "Larger" },
];

/** How large everything is, on this computer. */
function TextSize() {
  const [size, setSize] = useState(readTextScale);
  const [error, setError] = useState<unknown>(null);
  return (
    <Section title="Reading and keys">
      <SettingRow label="Size of text" error={error}>
        <Segmented
          label="Size of text"
          options={sizes}
          value={size}
          onChange={(next) => {
            setSize(next);
            void setTextScale(next).then(() => setError(null), setError);
          }}
        />
      </SettingRow>
      <SettingRow label="Shortcuts" hint="Ctrl+/ shows them on every screen">
        <Button onClick={showShortcuts}>Show all</Button>
      </SettingRow>
    </Section>
  );
}

/** Whether Lodestone may tell the user something while they do something else. */
function Notifications() {
  const settings = useNotificationSettings();
  const set = useSetNotifications();
  const attempt = useTryNotification();
  const now = settings.data;

  function hint(): ReactNode {
    const error = attempt.error ?? (now ? null : settings.error);
    if (error) return <span className="text-failed">{errorMessage(error)}</span>;
    if (!now) return "Asking your desktop…";
    if (!now.possible) return "This desktop does not show notifications. What needs you is still in this window.";
    if (attempt.isSuccess) return "One was sent. Look at your desktop.";
    return "When a task needs you, a plan is finished or work stopped, and you are in another window";
  }

  return (
    <SettingRow error={set.error} label="Desktop notifications" hint={<span role="status">{hint()}</span>}>
      {now && (
        <>
          <Button disabled={!now.possible} onClick={() => attempt.isPending || attempt.mutate()}>
            Try it
          </Button>
          <Switch
            label="Desktop notifications"
            checked={now.on}
            onChange={(on) => set.mutate(on)}
          />
        </>
      )}
      {!now && settings.isError && <Button onClick={() => void settings.refetch()}>Try again</Button>}
    </SettingRow>
  );
}

const programs = [
  { key: "editor", label: "Editor", example: "code" },
  { key: "terminal", label: "Terminal", example: "gnome-terminal" },
  { key: "files", label: "File manager", example: "xdg-open" },
] as const;

/** The user's own programs that open the folder of a project or a task. */
function Programs({ saved }: { saved: OpenCommands }) {
  const [own, setOwn] = useState(saved);
  const set = useSetOpenWith();
  const changed = programs.some((p) => own[p.key].trim() !== saved[p.key]);
  function save(e: FormEvent) {
    e.preventDefault();
    set.mutate({ editor: own.editor.trim(), terminal: own.terminal.trim(), files: own.files.trim() }, { onSuccess: () => toast.success("Saved") });
  }
  return (
    <form onSubmit={save}>
      {programs.map((p) => (
        <SettingRow key={p.key} label={p.label} hint="Leave it empty to find it automatically">
          <Input aria-label={p.label} value={own[p.key]} placeholder={p.example} onChange={(e) => setOwn({ ...own, [p.key]: e.target.value })} />
        </SettingRow>
      ))}
      <div className="flex items-center justify-end gap-2 py-2">
        {set.error && <span role="alert" className="text-failed">{errorMessage(set.error)}</span>}
        <Button type="submit" busy={set.isPending} disabled={!changed}>
          Save
        </Button>
      </div>
    </form>
  );
}

/** Which Lodestone this is, and the way to say that something is wrong with it. */
function Version() {
  const about = useAbout().data;
  const claude = useHealth().data?.claude.version;
  if (!about) return null;
  return (
    <SettingRow label="Version" hint="A report opens a form on GitHub in your browser. You see it before you send it.">
      <span className="text-fg2">{about.version}</span>
      <Button onClick={() => void openLink(reportAddress(reportFacts(about, claude)))}>Report a problem</Button>
    </SettingRow>
  );
}

/** What came out of the last question to GitHub, and when that was. */
function lastLook({ asked_at, problem, release }: Updates): ReactNode {
  if (asked_at == null) return "Not checked yet.";
  const when = formatRelative(asked_at);
  if (problem) return <span className="text-failed">{`GitHub could not be asked (${when}). ${problem}`}</span>;
  return `${release ? `${release.version} is available.` : "You have the newest version."} Last checked: ${when}.`;
}

/** Whether Lodestone asks GitHub for a newer version, and what is known about one. */
function LookForUpdates() {
  const updates = useUpdates();
  const set = useSetUpdates();
  const check = useCheckUpdates();
  const [isOpen, setOpen] = useState(false);
  const now = updates.data;

  function state(): ReactNode {
    if (check.isPending) return "Asking GitHub…";
    if (now) return lastLook(now);
    return updates.isError ? <span className="text-failed">{errorMessage(updates.error)}</span> : "Looking…";
  }

  return (
    <SettingRow
      label="Updates"
      error={set.error ?? check.error}
      hint={
        <>
          Asks GitHub once a day for the newest version. Nothing about you is sent, and nothing is installed.
          <span role="status" className="block">
            {state()}
          </span>
        </>
      }
    >
      {now?.release && <Button onClick={() => setOpen(true)}>What is new</Button>}
      {now && (
        <>
          <Button busy={check.isPending} onClick={() => check.mutate()}>
            Check now
          </Button>
          <Switch label="Look for updates once a day" checked={now.on === true} onChange={(on) => set.mutate(on)} />
        </>
      )}
      {!now && updates.isError && <Button onClick={() => void updates.refetch()}>Try again</Button>}
      {now?.release && <UpdateDialog release={now.release} updates={now} open={isOpen} onOpenChange={setOpen} />}
    </SettingRow>
  );
}

function SettingsContent({ settings }: { settings: AppSettings }) {
  const setTheme = useSetTheme();
  const setGoOn = useSetGoOnAfterLimit();
  const home = useHomeDir();
  const isShown = usePart();
  return (
    <div className="flex max-w-[800px] min-w-0 flex-col gap-6">
      {isShown("look") && <Section title="Appearance">
        <SettingRow label="Theme" error={setTheme.error}>
          <Segmented
            options={themes}
            value={settings.theme}
            onChange={(t) => setTheme.mutate(t)}
            label="Theme"
          />
        </SettingRow>
        <Motion />
      </Section>}
      {isShown("keys") && <TextSize />}
      {isShown("notifications") && <Section title="Notifications">
        <Notifications />
      </Section>}
      {isShown("claude") && <Section title="Claude Code">
        <ClaudePath key={settings.claude_path ?? ""} saved={settings.claude_path ?? ""} />
        <SettingRow error={setGoOn.error} label="Go on after a limit" hint="When the limit of your Claude plan is reached, wait until it ends and go on by itself. Lodestone's own budgets still count.">
          <Switch
            label="Go on after a limit of the Claude plan"
            checked={settings.go_on_after_limit}
            onChange={(on) => setGoOn.mutate(on)}
          />
        </SettingRow>
      </Section>}
      {isShown("programs") && <Section title="Open folders in">
        <Programs key={JSON.stringify(settings.open_with)} saved={settings.open_with} />
      </Section>}
      {isShown("app") && <Section title="This app">
        <Version />
        <LookForUpdates />
        <SettingRow label="Data folder" hint="Database, logs and daily backups">
          <span className="path truncate" title={settings.data_dir}>
            {shortPath(settings.data_dir, home)}
          </span>
          <CopyButton text={settings.data_dir} what="data folder path" />
        </SettingRow>
        <SettingRow label="Telemetry" hint="Lodestone collects nothing">
          <span className="text-fg2">Off</span>
        </SettingRow>
      </Section>}
    </div>
  );
}

/** Settings for the whole app. More rows join as their features are built. */
export function AppSettingsScreen() {
  const settings = useAppSettings();
  return (
    <SettingsPlace>
      {settings.data ? <SettingsContent settings={settings.data} />
        : settings.isError ? <ErrorState title="Could not load settings" error={settings.error} onRetry={() => settings.refetch()} />
        : <LoadingState as="form" label="Loading settings" rows={6} />}
    </SettingsPlace>
  );
}
