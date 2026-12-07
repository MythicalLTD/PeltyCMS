/** Max length for a line description (matches `invoice_items.description`). */
export const ITEM_DESCRIPTION_MAX = 500;
/** Max length for a per-line client-visible note (matches `invoice_items.notes`). */
export const ITEM_NOTES_MAX = 5000;

/** Build a PATCH body for description + line note, or null when invalid. */
export function itemNotesPayload(
  description: string,
  notes: string,
): { description: string; notes: string } | null {
  const desc = description.trim();
  const n = notes.trim();
  if (!desc || [...desc].length > ITEM_DESCRIPTION_MAX) return null;
  if ([...n].length > ITEM_NOTES_MAX) return null;
  return { description: desc, notes: n };
}
