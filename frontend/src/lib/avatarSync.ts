import { useEffect } from "react";
import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { api, setCsrfToken, type Me } from "./api";

const CHANNEL = "pelty-avatar";
const RECHECK_MS = 60_000;
const LISTS = [["admin", "users"], ["admin", "customers"], ["admin", "audit"]];

interface Change { userId: string; version: number | null }

/** Show a changed picture everywhere on this page: the signed-in user's and the lists of people. */
export function applyAvatar(qc: QueryClient, { userId, version }: Change): void {
  qc.setQueryData<Me | null>(["me"], (me) => (me?.id === userId ? { ...me, avatar_version: version } : me));
  for (const queryKey of LISTS) void qc.invalidateQueries({ queryKey });
}

/** After an upload or removal: update this tab and tell the user's other open tabs. */
export function announceAvatar(qc: QueryClient, userId: string, version: number | null): void {
  applyAvatar(qc, { userId, version });
  if (typeof BroadcastChannel === "undefined") return;
  const channel = new BroadcastChannel(CHANNEL);
  // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a BroadcastChannel is same-origin and takes no target
  channel.postMessage({ userId, version } satisfies Change);
  channel.close();
}

/** Follows picture changes from other tabs, and from other devices when the user comes back to this one. */
export function useAvatarSync(): void {
  const qc = useQueryClient();
  useEffect(() => {
    const channel = typeof BroadcastChannel === "undefined" ? null : new BroadcastChannel(CHANNEL);
    channel?.addEventListener("message", (e: MessageEvent<Change>) => applyAvatar(qc, e.data));
    let checked = Date.now();
    const recheck = async () => {
      const me = qc.getQueryData<Me | null>(["me"]);
      if (document.visibilityState !== "visible" || !me || Date.now() - checked < RECHECK_MS) return;
      checked = Date.now();
      // An expired session is left alone here: signing out mid-form would lose the user's input.
      const now = await api<Me>("/auth/me").catch(() => null);
      if (!now || now.id !== me.id) return;
      setCsrfToken(now.csrf_token);
      if (now.avatar_version !== me.avatar_version) applyAvatar(qc, { userId: now.id, version: now.avatar_version });
    };
    const onVisible = () => void recheck();
    document.addEventListener("visibilitychange", onVisible);
    return () => { channel?.close(); document.removeEventListener("visibilitychange", onVisible); };
  }, [qc]);
}
