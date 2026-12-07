import { describe, expect, it } from "vitest";
import { formatWithCurrency, persistCurrency, readStoredCurrency, type CurrencyInfo } from "./currency";

describe("currency preference helpers", () => {
  it("reads and writes the local cache key", async () => {
    const store = new Map<string, string>();
    const storage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => { store.set(k, v); },
    };
    expect(readStoredCurrency(storage)).toBeNull();
    // No fetch in unit tests: persist still writes locally even if the API call fails.
    const prev = globalThis.fetch;
    globalThis.fetch = (async () => { throw new Error("offline"); }) as typeof fetch;
    await expect(persistCurrency("ron", storage)).resolves.toBe("RON");
    globalThis.fetch = prev;
    expect(readStoredCurrency(storage)).toBe("RON");
  });

  it("formats with prefix/suffix when the code is not ISO-Intl", () => {
    const c: CurrencyInfo = {
      code: "QWX", exponent: 2, rate: "1", is_default: false,
      prefix: "", suffix: " Q", decimal_sep: ".", thousands_sep: ",",
    };
    expect(formatWithCurrency("49.75", c, "en", "QWX")).toBe("49.75 Q");
    expect(formatWithCurrency("1234.5", { ...c, prefix: "$", suffix: "" }, "en", "QWX")).toBe("$1,234.50");
  });
});
