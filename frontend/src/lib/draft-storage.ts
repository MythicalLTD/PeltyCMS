const PREFIX = "pelty-draft:";
const MAX_AGE = 7 * 24 * 60 * 60 * 1000;

interface Stored { at: number; base: string; value: string }

const keyOf = (user: string, id: string) => `${PREFIX}${user}:${id}`;

/** The saved form, or null when there is none, it expired, or the record changed since it was typed. */
export function readDraft(user: string, id: string, base: string): string | null {
  try {
    const raw = localStorage.getItem(keyOf(user, id));
    if (!raw) return null;
    const d = JSON.parse(raw) as Stored;
    if (d.base === base && d.value !== base && Date.now() - d.at < MAX_AGE) {
      JSON.parse(d.value);
      return d.value;
    }
  } catch {
    /* unreadable draft: dropped below */
  }
  removeDraft(user, id);
  return null;
}

export function writeDraft(user: string, id: string, base: string, value: string): void {
  try {
    localStorage.setItem(keyOf(user, id), JSON.stringify({ at: Date.now(), base, value } satisfies Stored));
  } catch {
    /* storage full or disabled */
  }
}

export function removeDraft(user: string, id: string): void {
  try {
    localStorage.removeItem(keyOf(user, id));
  } catch {
    /* storage disabled */
  }
}

/** Delete every saved draft, or every draft that belongs to somebody else. */
export function clearDrafts(keepUser?: string): void {
  try {
    for (const k of Object.keys(localStorage)) {
      if (k.startsWith(PREFIX) && !(keepUser && k.startsWith(`${PREFIX}${keepUser}:`))) localStorage.removeItem(k);
    }
  } catch {
    /* storage disabled */
  }
}
