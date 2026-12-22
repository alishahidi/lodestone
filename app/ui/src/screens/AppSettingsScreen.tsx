import { Check, Copy, Monitor, Moon, Sun } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { Theme } from "@/bindings";
import { Button } from "@/components/ui/Button";
import { PageHeader } from "@/components/ui/PageHeader";
import { ErrorState, LoadingState } from "@/components/ui/States";
import { cn } from "@/lib/cn";
import { useAppSettings, useSetTheme } from "@/queries/hooks";

const THEMES: { id: Theme; label: string; icon: ReactNode }[] = [
  { id: "dark", label: "Dark", icon: <Moon size={14} aria-hidden /> },
  { id: "light", label: "Light", icon: <Sun size={14} aria-hidden /> },
  { id: "system", label: "Match system", icon: <Monitor size={14} aria-hidden /> },
];

/** Miniature of the app in a theme, for the theme picker. */
function Swatch({ theme }: { theme: Theme }) {
  const dark = (
    <div className="flex h-full bg-[#0c0e12]">
      <div className="w-1/4 border-r border-white/10 bg-[#13161b]" />
      <div className="flex-1 space-y-1 p-1.5">
        <div className="h-1 w-1/2 rounded-full bg-[#86a9f2]" />
        <div className="h-3 rounded-sm bg-[#1a1e25]" />
        <div className="h-3 rounded-sm bg-[#1a1e25]" />
      </div>
    </div>
  );
  const light = (
    <div className="flex h-full bg-[#f4f5f7]">
      <div className="w-1/4 border-r border-black/10 bg-white" />
      <div className="flex-1 space-y-1 p-1.5">
        <div className="h-1 w-1/2 rounded-full bg-[#2a55b3]" />
        <div className="h-3 rounded-sm bg-white shadow-sm" />
        <div className="h-3 rounded-sm bg-white shadow-sm" />
      </div>
    </div>
  );
  return (
    <div aria-hidden className="relative h-14 overflow-hidden rounded-md ring-1 ring-line-strong">
      {theme === "light" ? light : theme === "dark" ? dark : (
        <>
          {dark}
          <div className="absolute inset-0 [clip-path:polygon(60%_0,100%_0,100%_100%,40%_100%)]">{light}</div>
        </>
      )}
    </div>
  );
}

function Section({ title, description, children }: { title: string; description: string; children: ReactNode }) {
  return (
    <section className="grid grid-cols-[14rem_minmax(0,1fr)] gap-8 border-t border-line py-8 first:border-t-0 first:pt-0">
      <div>
        <h2 className="text-sm font-bold">{title}</h2>
        <p className="mt-1 text-xs text-muted">{description}</p>
      </div>
      <div>{children}</div>
    </section>
  );
}

/** App settings: theme and data directory. Budgets and models join in later phases. */
export function AppSettingsScreen() {
  const settings = useAppSettings();
  const setTheme = useSetTheme();
  const [copied, setCopied] = useState(false);

  return (
    <div className="mx-auto max-w-4xl space-y-8 px-8 py-10">
      <PageHeader eyebrow="App" title="Settings" description="Applies to every workspace on this computer." />
      {settings.isPending && <LoadingState />}
      {settings.isError && <ErrorState error={settings.error} onRetry={() => settings.refetch()} />}
      {settings.data && (
        <div className="card p-6">
          <Section title="Theme" description="Dark suits long sessions. Match system follows your OS.">
            <div role="radiogroup" aria-label="Theme" className="grid grid-cols-3 gap-3">
              {THEMES.map((t) => {
                const active = settings.data.theme === t.id;
                return (
                  <button
                    key={t.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    onClick={() => setTheme.mutate(t.id)}
                    className={cn(
                      "rounded-lg p-2 text-left ring-1 transition duration-150",
                      active ? "bg-surface-2 ring-2 ring-accent" : "ring-line-strong hover:bg-surface-2/60",
                    )}
                  >
                    <Swatch theme={t.id} />
                    <span className={cn("mt-2 flex items-center gap-2 px-1 text-sm", active ? "text-fg" : "text-muted")}>
                      {t.icon}
                      {t.label}
                      {active && <Check size={14} className="ml-auto text-accent" aria-hidden />}
                    </span>
                  </button>
                );
              })}
            </div>
          </Section>
          <Section title="Data directory" description="Database, logs and daily backups. Nothing leaves this computer.">
            <div className="flex items-center gap-2">
              <code className="flex h-9 min-w-0 flex-1 items-center truncate rounded-md bg-bg px-3 text-xs ring-1 ring-line-strong ring-inset">
                {settings.data.data_dir}
              </code>
              <Button
                size="icon"
                className="h-9 w-9"
                aria-label="Copy path"
                onClick={() => {
                  void navigator.clipboard?.writeText(settings.data.data_dir).then(() => {
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                  });
                }}
              >
                {copied ? <Check size={14} className="text-st-done" aria-hidden /> : <Copy size={14} aria-hidden />}
              </Button>
            </div>
          </Section>
        </div>
      )}
    </div>
  );
}
