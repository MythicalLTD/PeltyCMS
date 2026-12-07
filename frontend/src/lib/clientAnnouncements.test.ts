import { describe, expect, it } from "vitest";
import {
  announcementStatus,
  dismissAnnouncement,
  formValid,
  fromLocalInput,
  readDismissed,
  toLocalInput,
  visibleAnnouncements,
  type ClientAnnouncement,
} from "./clientAnnouncements";

function ann(partial: Partial<ClientAnnouncement> & Pick<ClientAnnouncement, "id">): ClientAnnouncement {
  const now = Date.now();
  return {
    title: "Maint",
    body: "Tonight",
    tone: "warning",
    link_url: "",
    starts_at: new Date(now - 3_600_000).toISOString(),
    ends_at: new Date(now + 3_600_000).toISOString(),
    enabled: true,
    dismissible: true,
    sort_order: 0,
    created_at: new Date(now).toISOString(),
    updated_at: new Date(now).toISOString(),
    ...partial,
  };
}

describe("client announcements helpers", () => {
  it("classifies window status", () => {
    const now = Date.parse("2026-06-01T12:00:00Z");
    expect(announcementStatus(ann({ id: "1", enabled: false }), now)).toBe("off");
    expect(announcementStatus(ann({ id: "2", starts_at: "2026-06-01T13:00:00Z", ends_at: "2026-06-01T15:00:00Z" }), now)).toBe("scheduled");
    expect(announcementStatus(ann({ id: "3", starts_at: "2026-06-01T10:00:00Z", ends_at: "2026-06-01T11:00:00Z" }), now)).toBe("ended");
    expect(announcementStatus(ann({ id: "4", starts_at: "2026-06-01T11:00:00Z", ends_at: "2026-06-01T13:00:00Z" }), now)).toBe("running");
  });

  it("filters dismissed and inactive banners", () => {
    const now = Date.parse("2026-06-01T12:00:00Z");
    const items = [
      ann({ id: "a", starts_at: "2026-06-01T11:00:00Z", ends_at: "2026-06-01T13:00:00Z" }),
      ann({ id: "b", starts_at: "2026-06-01T11:00:00Z", ends_at: "2026-06-01T13:00:00Z", dismissible: false }),
      ann({ id: "c", starts_at: "2026-06-01T13:00:00Z", ends_at: "2026-06-01T15:00:00Z" }),
    ];
    expect(visibleAnnouncements(items, ["a"], now).map((x) => x.id)).toEqual(["b"]);
  });

  it("persists dismissals in storage", () => {
    const m = new Map<string, string>();
    const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
    expect(readDismissed(store)).toEqual([]);
    expect(dismissAnnouncement("x", store)).toEqual(["x"]);
    expect(dismissAnnouncement("x", store)).toEqual(["x"]);
    expect(dismissAnnouncement("y", store)).toEqual(["x", "y"]);
  });

  it("validates the admin form and round-trips local datetime", () => {
    expect(formValid({ title: "Hi", body: "Body", tone: "info", starts: "2026-01-01T10:00", ends: "2026-01-01T12:00" })).toBe(true);
    expect(formValid({ title: " ", body: "Body", tone: "info", starts: "2026-01-01T10:00", ends: "2026-01-01T12:00" })).toBe(false);
    expect(formValid({ title: "Hi", body: "Body", tone: "info", starts: "2026-01-01T12:00", ends: "2026-01-01T10:00" })).toBe(false);
    const iso = "2026-06-01T15:30:00.000Z";
    expect(fromLocalInput(toLocalInput(iso))).toBe(new Date(toLocalInput(iso)).toISOString());
  });
});
