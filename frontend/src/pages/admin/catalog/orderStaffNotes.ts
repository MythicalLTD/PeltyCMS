/** Max length for an admin order note (matches `order_notes.body` check). */
export const ORDER_NOTE_MAX = 5000;

/** Trim and accept a staff order note body. */
export function validOrderNote(body: string): boolean {
  const t = body.trim();
  return t.length > 0 && [...t].length <= ORDER_NOTE_MAX;
}

/** Author · time line for a note in the staff timeline. */
export function orderNoteMeta(
  author: string | null | undefined,
  createdAt: string,
  format: (iso: string) => string,
  missing = "-",
): string {
  return `${author?.trim() || missing} · ${format(createdAt)}`;
}
