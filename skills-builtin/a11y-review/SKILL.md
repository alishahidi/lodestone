---
name: a11y-review
description: Use it after a screen or a component was added or changed. It checks names, keyboard, focus, contrast and motion.
tags: [ui]
---

# Check a screen for everybody

Look at what the change touches, not at the whole app. Correct what you find, and add a test where the project tests its screens.

1. **Names.** Every control has a name that says what it does. A button with only an icon needs one. A field has a label that is
   tied to it: a placeholder is no label. An error belongs to its field (`aria-describedby`).
2. **The right element.** A button does something, a link leads somewhere. A `div` with a click handler is neither. Headings go
   down one level at a time. A list is a list, a table is a table.
3. **Keyboard.** Everything that works with a mouse works with Tab, Enter, Space, the arrow keys and Escape. The order follows what
   is seen. Nothing keeps the focus for ever.
4. **Focus.** It can be seen. A dialog takes it, keeps it, and gives it back. When the focused thing goes away, the focus goes to
   a sensible place, not to the top of the page.
5. **Colour is never the only sign.** A state also has a word, a shape or an icon. Text has a contrast of 4.5 to 1, large text and the
   edges of controls 3 to 1, in every theme.
6. **What changes is said.** A message that appears by itself is in a live region, once, and not for every small step.
7. **Size and motion.** At 200 % zoom nothing is cut off. With `prefers-reduced-motion` nothing slides or blinks.

In the summary, say what you checked by reading the code only. Nobody has heard a screen until somebody used a screen reader.
