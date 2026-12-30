# Design

How Lodestone looks and behaves. The colours are in `app/ui/src/styles/tokens.css`, the styles in
`app/ui/src/styles/components.css`, and the components in `app/ui/src/components/`. `logo/` holds the magnet and the word as
SVG, for dark and light, and the opening animation as GIFs.

## The look in short

- Warm graphite (`#1e1d1c`) with soft off-white text (`#cac7bf`), about 10:1. Light theme on warm paper
  (`#efebe3`). One muted steel-blue accent.
- Fantasque Sans Mono everywhere, regular and bold only, with tabular numbers.
- Structure from alignment, hairlines and tables, not cards. Radii 2–6 px.
- Every status has its own glyph shape and word (`.st-*` in `components.css`); colour only reinforces them:

  | Status | Glyph |
  | --- | --- |
  | todo | empty ring |
  | ready | ring with a dot |
  | in progress | half-filled ring |
  | verifying | dashed ring with a tick |
  | done | tick |
  | failed | cross |
  | blocked | square with a bar |
  | needs human | diamond with "!" |
  | skipped | slashed ring |
  | paused | two bars |
- Runs are drawn as a "tape": one tick per tool call.

## The logo

- The magnet with the blue stone is the icon everywhere. Where there is room it opens into the word "lodestone", and
  the magnet becomes its "n".
- In the app: `<Logo extended={open} />` in `src/components/Logo.tsx`. It opens in 760 ms, can turn back half way, and
  switches at once when the user has turned motion off.
- The sidebar uses it: a click on the logo, or on Collapse at the bottom, switches between the full sidebar and a
  48 px strip of icons. The app remembers the choice.
- The sidebar has three groups: the last talks, the places of one chosen project, and the places of the workspace. A group closes with a click on its name. In a low window the foot is one row of signs.
- The line below every screen says where you are and what works: project, branch, files that are not committed, what runs, what needs you, the budget, the bell and Claude Code.
- App icons come from `app/src-tauri/icons/lodestone.svg`: run `pnpm tauri icon app/src-tauri/icons/lodestone.svg`,
  then delete the `android` and `ios` folders it makes.

## How things behave

- **Buttons:** one filled button for each place. A button that only leads somewhere is outlined. Quiet ones have a soft
  ground, so that they never look like text. What is seldom used is behind "..." (`More` in `components/Menu.tsx`). A
  button that is off says why. A busy one shows a small sign that turns, keeps its width and cannot be pressed twice.
- **Lists to choose from** are our own (`components/Select.tsx`), with a tick, the keys, and a search box where they are
  long.
- **Dialogs** stay open while a change is being saved, and give the focus back to the button that opened them. They scroll
  when the window is too low. The safe choice comes first in the footer.
- **Every page is a place** (`components/Place.tsx`): one line with its name, a note and its buttons, and below it the content, which alone scrolls. No second title and no strip above it.
- **Places with parts beside each other** (`components/Panes.tsx`): what there is at the left, one of it in the middle, its details at the right. Each scrolls by itself, and the borders can be pulled. Under 960 px
  the details cover the rest, and under 640 px one part is seen at a time.
- **Loading** (`components/Loading.tsx`): grey shapes in the form of what comes, seen only after 150 ms. Their room is
  there at once, so nothing jumps.
- **Motion** (`--quick`, `--calm`, `lib/motion.ts`, `components/Moves.tsx`): 120 to 220 ms, and nothing changes
  its place when the user or the computer asks for less motion. A sign of work never stands still (D131).
- **Numbers** are never cut off. A name that is cut shows itself whole under the pointer.
- **Text in both directions:** what people write takes its own direction, so Persian or Arabic reads right.
- **Sizes:** a screen works from 960 × 600 up, and with 200 % zoom. Under 800 px the sidebar is a strip of icons, and
  tables scroll sideways.
- **Everything works with the keyboard** and has a name for a screen reader. Text has a contrast of at least 4.5:1 on
  every ground, in both themes.

`pnpm --filter @lodestone/ui test:browser` checks most of this on every screen.
