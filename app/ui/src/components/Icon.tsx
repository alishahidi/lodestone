import * as L from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { cn } from "@/lib/cn";

/** The design's icon set: one name per meaning, drawn by lucide at 16 px. */
export const icons = {
  collapse: L.PanelLeftClose,
  expand: L.PanelLeftOpen,
  home: L.House,
  folder: L.Folder,
  activity: L.Activity,
  kanban: L.SquareKanban,
  inbox: L.Inbox,
  library: L.Library,
  links: L.Waypoints,
  gauge: L.Gauge,
  report: L.FileChartColumn,
  settings: L.Settings,
  wrench: L.Wrench,
  "chevrons-up-down": L.ChevronsUpDown,
  search: L.Search,
  bell: L.Bell,
  pause: L.Pause,
  play: L.Play,
  skip: L.SkipForward,
  plus: L.Plus,
  split: L.Split,
  sun: L.Sun,
  moon: L.Moon,
  task: L.SquareCheck,
  table: L.Table,
  tiles: L.LayoutGrid,
  x: L.X,
  check: L.Check,
  copy: L.Copy,
  cut: L.Scissors,
  paste: L.ClipboardPaste,
  select: L.TextSelect,
  refresh: L.RefreshCw,
  file: L.FileText,
  image: L.Image,
  upload: L.Upload,
  download: L.Download,
  chev: L.ChevronRight,
  chevd: L.ChevronDown,
  up: L.ArrowUp,
  down: L.ArrowDown,
  right: L.ArrowRight,
  sort: L.ArrowUpDown,
  git: L.GitBranch,
  commit: L.GitCommitHorizontal,
  undo: L.Undo2,
  retry: L.RotateCcw,
  stop: L.Square,
  send: L.SendHorizontal,
  shield: L.Shield,
  alert: L.TriangleAlert,
  lock: L.Lock,
  more: L.Ellipsis,
  edit: L.Pencil,
  trash: L.Trash2,
  clock: L.Clock,
  bot: L.Bot,
  terminal: L.Terminal,
  eye: L.Eye,
  cloudoff: L.CloudOff,
  bug: L.Bug,
  grip: L.GripVertical,
  tree: L.ListTree,
  list: L.List,
  note: L.MessageSquare,
} satisfies Record<string, LucideIcon>;

/** A name from {@link icons}. */
export type IconName = keyof typeof icons;

/** A 16 px icon. Decorative unless `label` is given. */
export function Icon({ name, label, className }: { name: IconName; label?: string; className?: string }) {
  const Glyph = icons[name];
  return (
    <Glyph
      size={16}
      strokeWidth={1.75}
      className={cn("shrink-0", className)}
      aria-hidden={label ? undefined : true}
      aria-label={label}
      role={label ? "img" : undefined}
    />
  );
}
