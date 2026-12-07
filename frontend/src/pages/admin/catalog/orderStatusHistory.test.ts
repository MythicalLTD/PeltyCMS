import { describe, expect, it } from "vitest";
import { orderStatusTransitionLabel } from "./orderStatusHistory";

describe("orderStatusTransitionLabel", () => {
  const t = (key: string, vars?: Record<string, string>) => {
    if (key === "admin_orders.status_placed") return `Placed (${vars?.status})`;
    if (key === "admin_orders.status_changed") return `${vars?.from} → ${vars?.to}`;
    return key;
  };
  const tCode = (key: string) => (key === "status.pending" ? "Pending" : key === "status.active" ? "Active" : key);

  it("labels initial placement", () => {
    expect(orderStatusTransitionLabel(null, "pending", t, tCode)).toBe("Placed (Pending)");
  });

  it("labels transitions", () => {
    expect(orderStatusTransitionLabel("pending", "active", t, tCode)).toBe("Pending → Active");
  });
});