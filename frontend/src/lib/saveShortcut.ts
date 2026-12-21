import { useEffect } from "react";

const LAYER = ["dialog-content", "sheet-content", "alert-dialog-content"].map((s) => `[data-slot="${s}"][data-state="open"]`).join(",");
const SUBMIT = 'button[type="submit"]';

const last = <T,>(xs: Iterable<T>): T | undefined => [...xs].at(-1);

/** The button Ctrl+S presses in an open dialog, or undefined when there is no single safe choice. */
function dialogButton(layer: Element): HTMLButtonElement | undefined {
  const focused = document.activeElement?.closest("form");
  const inFocused = focused && layer.contains(focused) ? focused.querySelector<HTMLButtonElement>(SUBMIT) : null;
  if (inFocused) return inFocused;
  const footer = last(layer.querySelectorAll('[data-slot="dialog-footer"]'));
  const submit = footer?.querySelector<HTMLButtonElement>(SUBMIT);
  if (submit) return submit;
  const actions = footer?.querySelectorAll<HTMLButtonElement>("button:not([data-draft-discard])");
  if (actions?.length === 1) return actions[0];
  const submits = layer.querySelectorAll<HTMLButtonElement>(SUBMIT);
  return submits.length === 1 ? submits[0] : undefined;
}

function press(b: HTMLButtonElement | null | undefined): void {
  // Deleting, refunding and the like stay a deliberate click.
  if (!b || b.dataset.variant === "destructive" || b.closest('[data-save-shortcut="off"]')) return;
  if (!b.disabled) b.click();
  else b.form?.reportValidity();
}

export function handleSaveShortcut(e: KeyboardEvent): void {
  if (e.defaultPrevented || e.key.toLowerCase() !== "s" || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
  // Focus is trapped in the top dialog; DOM order alone is wrong when nested dialogs mount together.
  const layer = document.activeElement?.closest(LAYER) ?? last(document.querySelectorAll(LAYER));
  if (layer) {
    e.preventDefault();
    const inPicker = document.activeElement?.closest('[data-slot="select-content"]');
    if (!e.repeat && !inPicker && layer.getAttribute("data-slot") !== "alert-dialog-content") press(dialogButton(layer));
    return;
  }
  if (!window.location.pathname.startsWith("/admin")) return;
  const button = document.activeElement?.closest("form")?.querySelector<HTMLButtonElement>(SUBMIT);
  if (!button) return;
  e.preventDefault();
  if (!e.repeat) press(button);
}

/** Ctrl+S / Cmd+S saves the open dialog, or the admin form being edited. */
export function useSaveShortcut(): void {
  useEffect(() => {
    document.addEventListener("keydown", handleSaveShortcut);
    return () => document.removeEventListener("keydown", handleSaveShortcut);
  }, []);
}
