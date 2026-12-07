/** Build the pin/unpin request for a customer note (sticky toggle without rewriting body). */
export function notePinPath(customerId: string, noteId: string): string {
  return `/admin/customers/${encodeURIComponent(customerId)}/notes/${encodeURIComponent(noteId)}/pin`;
}

export function notePinBody(sticky: boolean): { sticky: boolean } {
  return { sticky };
}

export type CustomerNotePinSort = {
  sticky: boolean;
  pinned_at?: string | null;
  created_at: string;
  id: string;
};

/** Pinned notes first, then newest pin time / created_at within each group. */
export function sortNotesByPin<T extends CustomerNotePinSort>(notes: T[]): T[] {
  return notes.toSorted((a, b) => {
    if (a.sticky !== b.sticky) return a.sticky ? -1 : 1;
    const ap = a.pinned_at ?? "";
    const bp = b.pinned_at ?? "";
    if (ap !== bp) return bp.localeCompare(ap);
    if (a.created_at !== b.created_at) return b.created_at.localeCompare(a.created_at);
    return b.id.localeCompare(a.id);
  });
}