import { describe, expect, it } from "vitest";
import type { TranslationKey } from "@/lib/i18n-core";
import { orderStatusTransitionLabel } from "./orderStatusHistory";

const t = (key: TranslationKey, vars?: Record<string, string | number>) => {
  if (key === "admin_orders.status_placed") return `Placed (${vars?.status})`;
  if (key === "admin_orders.status_changed") return `${vars?.from} → ${vars?.to}`;
  return key;
};
const tCode = (key: string) => (key === "status.pending" ? "Pending" : key === "status.active" ? "Active" : key);

describe("orderStatusTransitionLabel", () => {
  it("labels initial placement", () => {
    expect(orderStatusTransitionLabel(null, "pending", t, tCode)).toBe("Placed (Pending)");
  });

  it("labels transitions", () => {
    expect(orderStatusTransitionLabel("pending", "active", t, tCode)).toBe("Pending → Active");
  });
});
