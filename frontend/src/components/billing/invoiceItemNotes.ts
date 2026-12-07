/** Max length for a line description (matches `invoice_items.description`). */
export const ITEM_DESCRIPTION_MAX = 500;
/** Max length for a per-line staff note (matches `invoice_items.admin_notes`). */
export const ITEM_ADMIN_NOTES_MAX = 5000;

/** Build a PATCH body for description + staff note, or null when invalid. */
export function itemNotesPayload(
  description: string,
  adminNotes: string,
): { description: string; admin_notes: string } | null {
  const desc = description.trim();
  const notes = adminNotes.trim();
  if (!desc || [...desc].length > ITEM_DESCRIPTION_MAX) return null;
  if ([...notes].length > ITEM_ADMIN_NOTES_MAX) return null;
  return { description: desc, admin_notes: notes };
}
