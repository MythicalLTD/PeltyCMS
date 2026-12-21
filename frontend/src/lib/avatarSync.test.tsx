// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { cleanup, render, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { announceAvatar, useAvatarSync } from "./avatarSync";
import type { Me } from "./api";

afterEach(() => { cleanup(); vi.unstubAllGlobals(); vi.restoreAllMocks(); });

function Tab() { useAvatarSync(); return null; }
const client = (id: string) => { const qc = new QueryClient(); qc.setQueryData(["me"], { id, avatar_version: null, csrf_token: "x" }); return qc; };
const version = (qc: QueryClient) => qc.getQueryData<Me>(["me"])?.avatar_version;

it("updates this tab, the user's other tabs and their people lists, but not another user", async () => {
  const [here, other, stranger] = [client("u1"), client("u1"), client("u2")];
  other.setQueryData(["admin", "users", 1], { items: [] });
  render(<><QueryClientProvider client={other}><Tab /></QueryClientProvider><QueryClientProvider client={stranger}><Tab /></QueryClientProvider></>);
  announceAvatar(here, "u1", 7);
  expect(version(here)).toBe(7);
  await waitFor(() => expect(version(other)).toBe(7));
  expect(other.getQueryState(["admin", "users", 1])?.isInvalidated).toBe(true);
  expect(version(stranger)).toBeNull();
});

it("picks up a change from another device when the tab is shown again", async () => {
  const fetch = vi.fn<() => Promise<Response>>(async () => new Response(JSON.stringify({ id: "u1", avatar_version: 9, csrf_token: "y" }), { status: 200 }));
  vi.stubGlobal("fetch", fetch);
  const qc = client("u1");
  render(<QueryClientProvider client={qc}><Tab /></QueryClientProvider>);
  document.dispatchEvent(new Event("visibilitychange"));
  expect(fetch).not.toHaveBeenCalled();
  const later = Date.now() + 61_000;
  vi.spyOn(Date, "now").mockReturnValue(later);
  document.dispatchEvent(new Event("visibilitychange"));
  await waitFor(() => expect(version(qc)).toBe(9));
});
