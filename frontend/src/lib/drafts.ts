import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { cacheUser } from "./query-cache";
import { readDraft, removeDraft, writeDraft } from "./draft-storage";

const SAVE_DELAY = 400;

export type DraftStatus = "idle" | "saved" | "restored";
export interface DialogDraft {
  status: DraftStatus;
  /** Put the form back to how it opened and forget the draft. */
  discard: () => void;
  /** Call after a successful submit. */
  clear: () => void;
}

interface Session { user: string; id: string; base: string; last: string; timer?: ReturnType<typeof setTimeout> }

/**
 * Keeps unsent dialog input in this browser and puts it back on the next open.
 * `value` must hold the form's starting state on the first open render, and never a password or secret.
 */
export function useDialogDraft<T>(id: string, open: boolean, value: T, restore: (value: T) => void): DialogDraft {
  const [status, setStatus] = useState<DraftStatus>("idle");
  const session = useRef<Session | null>(null);
  const lastKey = useRef<{ user: string; id: string } | null>(null);
  const restoreRef = useRef(restore);
  useEffect(() => { restoreRef.current = restore; });
  const json = open ? JSON.stringify(value) : "";

  const flush = useCallback(() => {
    const s = session.current;
    if (!s?.timer) return;
    clearTimeout(s.timer);
    s.timer = undefined;
    if (s.last === s.base) removeDraft(s.user, s.id);
    else writeDraft(s.user, s.id, s.base, s.last);
  }, []);

  useEffect(() => {
    if (!open) {
      flush();
      session.current = null;
      return;
    }
    const s = session.current;
    if (!s) {
      const user = cacheUser();
      if (!user) return;
      session.current = { user, id, base: json, last: json };
      lastKey.current = { user, id };
      const stored = readDraft(user, id, json);
      // oxlint-disable-next-line react/set-state-in-effect -- only known after reading browser storage
      setStatus(stored ? "restored" : "idle");
      if (stored) {
        session.current.last = stored;
        restoreRef.current(JSON.parse(stored) as T);
      }
      return;
    }
    if (json === s.last) return;
    s.last = json;
    clearTimeout(s.timer);
    s.timer = setTimeout(() => {
      flush();
      setStatus(s.last === s.base ? "idle" : "saved");
    }, SAVE_DELAY);
  }, [open, json, id, flush]);

  useEffect(() => {
    window.addEventListener("pagehide", flush);
    return () => { window.removeEventListener("pagehide", flush); flush(); };
  }, [flush]);

  const clear = useCallback(() => {
    clearTimeout(session.current?.timer);
    if (session.current) session.current.timer = undefined;
    if (lastKey.current) removeDraft(lastKey.current.user, lastKey.current.id);
    setStatus("idle");
  }, []);
  const discard = useCallback(() => {
    const s = session.current;
    clear();
    if (!s) return;
    s.last = s.base;
    restoreRef.current(JSON.parse(s.base) as T);
  }, [clear]);

  return useMemo(() => ({ status, discard, clear }), [status, discard, clear]);
}
