import { describe, expect, it } from "vitest";
import {
  actionLabel,
  partitionActions,
  requiredFieldsReady,
  resolveActionMeta,
  resolveTabs,
  type ActionMeta,
  type ModulePanel,
} from "./serviceModule";

const basePanel = (over: Partial<ModulePanel> = {}): ModulePanel => ({
  module: "licensing",
  status: "active",
  actions: ["reissue"],
  usage: null,
  data: { license_key: "PC-AAAA" },
  initial_password: null,
  ...over,
});

describe("service module panel helpers", () => {
  it("prefers API action_meta over legacy action ids", () => {
    const meta = resolveActionMeta(
      {
        actions: ["reissue", "start"],
        action_meta: [
          { id: "reissue", label: "Reissue key", description: "Wipe bind", danger: true, fields: [] },
        ],
      },
      "New password",
    );
    expect(meta).toHaveLength(1);
    expect(meta[0]?.label).toBe("Reissue key");
    expect(meta[0]?.danger).toBe(true);
  });

  it("synthesizes password fields for legacy password actions", () => {
    const meta = resolveActionMeta({ actions: ["change_password", "stop"], action_meta: [] }, "PW");
    expect(meta.find((a) => a.id === "change_password")?.fields[0]).toMatchObject({
      key: "password",
      label: "PW",
      kind: "password",
    });
    expect(meta.find((a) => a.id === "stop")?.danger).toBe(true);
  });

  it("builds fallback tabs from panel contents", () => {
    const tabs = resolveTabs(
      basePanel({ usage: { cpu: 1 }, actions: ["reissue"], tabs: [] }),
      { overview: "O", details: "D", usage: "U", actions: "A" },
    );
    expect(tabs.map((t) => t.kind)).toEqual(["overview", "data", "usage", "actions"]);
  });

  it("keeps product-declared tabs as-is", () => {
    const tabs = resolveTabs(
      basePanel({
        tabs: [
          { id: "help", title: "Help", kind: "view", view: { type: "text", text: "Hi" } },
          { id: "actions", title: "Actions", kind: "actions" },
        ],
      }),
      { overview: "O", details: "D", usage: "U", actions: "A" },
    );
    expect(tabs).toHaveLength(2);
    expect(tabs[0]?.id).toBe("help");
  });

  it("uses translated fallback when label equals id", () => {
    const id = "power_on";
    expect(actionLabel({ id, label: id, description: "", danger: false, fields: [] }, (x) => `L:${x}`)).toBe("L:power_on");
    expect(actionLabel({ id, label: "Power on", description: "", danger: false, fields: [] }, (x) => `L:${x}`)).toBe("Power on");
  });

  it("gates submit on required fields", () => {
    const a: ActionMeta = {
      id: "reissue",
      label: "Reissue",
      description: "",
      danger: true,
      fields: [
        { key: "reason", label: "Reason", kind: "select", required: true, choices: ["lost"] },
        { key: "note", label: "Note", kind: "text", required: false, choices: [] },
      ],
    };
    expect(requiredFieldsReady(a, undefined)).toBe(false);
    expect(requiredFieldsReady(a, { reason: "  " })).toBe(false);
    expect(requiredFieldsReady(a, { reason: "lost" })).toBe(true);
  });

  it("partitions instant buttons from forms", () => {
    const { buttons, forms } = partitionActions([
      { id: "start", label: "Start", description: "", danger: false, fields: [] },
      { id: "change_password", label: "PW", description: "", danger: false, fields: [{ key: "password", label: "P", kind: "password", required: false, choices: [] }] },
    ]);
    expect(buttons.map((b) => b.id)).toEqual(["start"]);
    expect(forms.map((f) => f.id)).toEqual(["change_password"]);
  });
});
