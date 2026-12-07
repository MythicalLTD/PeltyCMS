import { describe, expect, it } from "vitest";
import { EMPTY_EMAIL_FILTERS, emailLogQuery } from "./EmailLog";

describe("emailLogQuery", () => {
  it("drops blank filters", () => {
    expect(emailLogQuery(EMPTY_EMAIL_FILTERS)).toBe("");
    expect(emailLogQuery({ ...EMPTY_EMAIL_FILTERS, to: "  " })).toBe("");
  });

  it("encodes to, subject, status and date range", () => {
    const qs = emailLogQuery({
      to: "a@b.test",
      subject: "Invoice",
      status: "failed",
      from: "2025-01-01",
      until: "2025-01-31",
      q: "",
    });
    const p = new URLSearchParams(qs);
    expect(p.get("to")).toBe("a@b.test");
    expect(p.get("subject")).toBe("Invoice");
    expect(p.get("status")).toBe("failed");
    expect(p.get("from")).toBe("2025-01-01");
    expect(p.get("until")).toBe("2025-01-31");
    expect(p.has("q")).toBe(false);
  });
});
