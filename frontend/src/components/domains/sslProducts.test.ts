import { describe, expect, it } from "vitest";
import { sslProductVariant } from "./sslProducts";

describe("sslProductVariant", () => {
  it("maps certificate statuses", () => {
    expect(sslProductVariant("valid")).toBe("default");
    expect(sslProductVariant("expiring")).toBe("secondary");
    expect(sslProductVariant("expired")).toBe("destructive");
  });
});