/** Whether a dialog, a menu or a list is open that the palette would cover. The tray only closes. */
export const hasDialog = () => document.querySelector('[role="dialog"][data-state="open"]:not([data-tray]), [role="menu"], .pop:not([data-picture])') !== null;
