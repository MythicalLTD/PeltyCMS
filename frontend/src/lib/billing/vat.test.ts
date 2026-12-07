import { describe, expect, it } from "vitest";
import { normalizeVat, vatFormatOk, vatHint } from "./vat";

describe("vat helpers", () => {
  it("normalizes separators and country prefixes", () => {
    expect(normalizeVat("DE", "de 123.456-789")).toBe("DE123456789");
    expect(normalizeVat("GR", "123456789")).toBe("EL123456789");
    expect(normalizeVat("DE", "GR123456789")).toBe("EL123456789");
    expect(normalizeVat("", "")).toBe("");
  });

  it("checks EU formats", () => {
    expect(vatFormatOk("DE136695976")).toBe(true);
    expect(vatFormatOk("NL004495445B01")).toBe(true);
    expect(vatFormatOk("ATU12345678")).toBe(true);
    expect(vatFormatOk("RO18547290")).toBe(true);
    expect(vatFormatOk("DE12")).toBe(false);
    expect(vatFormatOk("XX123456789")).toBe(false);
  });

  it("returns UX hints", () => {
    expect(vatHint("DE", "")).toBe("empty");
    expect(vatHint("DE", "136695976")).toBe("ok");
    expect(vatHint("DE", "12")).toBe("invalid");
  });
});
