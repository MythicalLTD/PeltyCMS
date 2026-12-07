import { describe, expect, it } from "vitest";
import { buildConfig, gatewayFormFromConfig, type Gateway, type SettingField } from "./Gateways";

const f = (key: string, kind: string, options: string[] = []): SettingField => ({ key, kind, required: false, options });

describe("buildConfig", () => {
  const settings = [f("display_name", "text"), f("currencies", "text"), f("live", "bool"), f("webhook", "json"), f("min_amount", "number")];
  it("drops empty values, splits currencies and parses JSON", () => {
    const r = buildConfig(settings, { display_name: " Card ", currencies: "eur, ron usd", live: true, webhook: '{"secret":"s"}', min_amount: "" });
    expect(r.bad).toBeUndefined();
    expect(r.config).toEqual({ display_name: "Card", currencies: "EUR,RON,USD", live: true, webhook: { secret: "s" } });
  });
  it("omits false booleans", () => {
    expect(buildConfig([f("live", "bool")], { live: false }).config).toEqual({});
  });
  it("reports the field with invalid JSON", () => {
    expect(buildConfig(settings, { webhook: "{nope" }).bad).toBe("webhook");
  });
  it("keeps Mollie payment_method select values", () => {
    const settings = [f("payment_method", "select", ["auto", "ideal", "bancontact"])];
    expect(buildConfig(settings, { payment_method: "bancontact" }).config).toEqual({ payment_method: "bancontact" });
  });
});

describe("gatewayFormFromConfig", () => {
  it("defaults payment_method select to auto when unset", () => {
    const g = {
      id: "mollie", kind: "mollie", name: "Mollie", custom: false, enabled: true,
      capabilities: {}, config: {}, secrets: {}, currencies: ["EUR"], webhook_path: "/webhooks/mollie",
      settings: [f("payment_method", "select", ["auto", "ideal", "bancontact"])],
    } as Gateway;
    expect(gatewayFormFromConfig(g).payment_method).toBe("auto");
  });
});
