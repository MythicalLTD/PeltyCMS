// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { OrderFormFieldEditor } from "./OrderFormFieldEditor";

vi.mock("@/lib/i18n", () => ({
  useI18n: () => ({
    t: (key: string) => (key === "order_forms.untitled_field" ? "Untitled" : key),
    tCode: (key: string) => key,
  }),
}));

const kinds = ["text", "textarea", "select", "checkbox", "email", "number"] as const;

afterEach(() => cleanup());

describe("OrderFormFieldEditor", () => {
  it("reorders via arrow buttons and shows preview", () => {
    const onChange = vi.fn<(next: { key: string; label: string; kind: "text" | "textarea" | "select" | "checkbox" | "email" | "number"; required: boolean; options: string[] }[]) => void>();
    const fields = [
      { key: "first", label: "First", kind: "text" as const, required: false, options: [] },
      { key: "second", label: "Second", kind: "text" as const, required: false, options: [] },
    ];
    render(<OrderFormFieldEditor fields={fields} fieldKinds={[...kinds]} onChange={onChange} />);
    expect(screen.getByTestId("order-form-fields")).toBeTruthy();
    expect(screen.getByLabelText("First")).toBeTruthy();
    const downs = screen.getAllByLabelText("order_forms.move_down");
    fireEvent.click(downs[0]!);
    expect(onChange).toHaveBeenCalledWith([
      { key: "second", label: "Second", kind: "text", required: false, options: [] },
      { key: "first", label: "First", kind: "text", required: false, options: [] },
    ]);
  });
});