import { describe, expect, it } from "vitest";
import { eppMessagesPath } from "./eppMessages";

describe("eppMessagesPath", () => {
  it("includes status for pending/acked filters", () => {
    expect(eppMessagesPath("mock", "pending")).toBe(
      "/admin/domains/epp-messages?registrar=mock&limit=50&status=pending",
    );
    expect(eppMessagesPath("mock", "acked", 25)).toBe(
      "/admin/domains/epp-messages?registrar=mock&limit=25&status=acked",
    );
  });

  it("omits status when listing all", () => {
    expect(eppMessagesPath("enom", "all")).toBe(
      "/admin/domains/epp-messages?registrar=enom&limit=50",
    );
  });
});
