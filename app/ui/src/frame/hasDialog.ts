/** Whether a dialog or a menu is open that the palette would cover. The tray only closes. */
export const hasDialog = () => document.querySelector('[role="dialog"][data-state="open"]:not([data-tray]), [role="menu"]') !== null;
