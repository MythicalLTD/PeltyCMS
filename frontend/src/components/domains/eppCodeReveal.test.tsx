// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EppCodeReveal } from "./EppCodeReveal";

vi.mock("@/lib/i18n", () => ({
  useI18n: () => ({
    t: (k: string) => k,
    tCode: (k: string) => k,
  }),
}));

vi.mock("@tanstack/react-query", () => ({
  useMutation: () => ({ isPending: false, mutate: vi.fn<() => void>() }),
}));

afterEach(() => cleanup());

describe("EppCodeReveal", () => {
  it("disables reveal while registrar lock is on", () => {
    render(<EppCodeReveal endpoint="/client/domains/x/epp" locked />);
    const btn = screen.getByRole("button", { name: "domains.epp_reveal" }) as HTMLButtonElement;
    expect(btn.disabled).toBe(true);
    expect(screen.getByText("domains.epp_locked_hint")).toBeTruthy();
  });

  it("enables reveal when unlocked", () => {
    render(<EppCodeReveal endpoint="/admin/domains/x/epp" locked={false} hint="domains.epp_admin_hint" />);
    const btn = screen.getByRole("button", { name: "domains.epp_reveal" }) as HTMLButtonElement;
    expect(btn.disabled).toBe(false);
    expect(screen.getByText("domains.epp_admin_hint")).toBeTruthy();
  });
});
