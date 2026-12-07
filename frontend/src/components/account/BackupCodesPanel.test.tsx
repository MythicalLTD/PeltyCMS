// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nProvider } from "@/lib/i18n";
import { BackupCodesPanel, downloadText } from "./BackupCodesPanel";

beforeEach(() => {
  vi.stubGlobal("fetch", vi.fn<(input: RequestInfo | URL, _init?: RequestInit) => Promise<Response>>(async (input: RequestInfo | URL) => {
    const url = String(input);
    if (url.includes("/i18n")) return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }] }), { status: 200 });
    if (url.endsWith("/auth/mfa/recovery-codes/download")) {
      return new Response("# PeltyCMS recovery codes\nabcde-fghij\n", {
        status: 200,
        headers: { "content-type": "text/plain", "content-disposition": "attachment; filename=\"peltycms-recovery-codes.txt\"" },
      });
    }
    return new Response(JSON.stringify({}), { status: 200 });
  }));
  Object.assign(navigator, { clipboard: { writeText: vi.fn<() => Promise<void>>(async () => undefined) } });
});
afterEach(() => { cleanup(); vi.unstubAllGlobals(); vi.restoreAllMocks(); });

describe("BackupCodesPanel", () => {
  it("downloads once and requires confirm before continue", async () => {
    const onDone = vi.fn<() => void>();
    const createObjectURL = vi.fn<() => string>(() => "blob:codes");
    const revokeObjectURL = vi.fn<() => void>();
    vi.stubGlobal("URL", { ...URL, createObjectURL, revokeObjectURL });
    const click = vi.fn<() => void>();
    const realCreate = Document.prototype.createElement;
    vi.spyOn(document, "createElement").mockImplementation(function (this: Document, tag: string, options?: ElementCreationOptions) {
      const el = realCreate.call(this, tag, options);
      if (tag === "a") Object.defineProperty(el, "click", { value: click });
      return el;
    });

    render(
      <I18nProvider>
        <BackupCodesPanel codes={["abcde-fghij", "klmno-pqrst"]} onDone={onDone} />
      </I18nProvider>,
    );

    const cont = await screen.findByRole("button", { name: /continue/i });
    expect((cont as HTMLButtonElement).disabled).toBe(true);

    fireEvent.click(screen.getByRole("button", { name: /download codes/i }));
    await waitFor(() => expect(click).toHaveBeenCalled());
    expect(fetch).toHaveBeenCalledWith(
      "/api/v1/auth/mfa/recovery-codes/download",
      expect.objectContaining({ credentials: "same-origin" }),
    );

    fireEvent.click(screen.getByRole("checkbox"));
    expect((cont as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(cont);
    expect(onDone).toHaveBeenCalled();
  });

  it("falls back to client-side file when the server reveal is gone", async () => {
    vi.mocked(fetch).mockImplementation(async (input: RequestInfo | URL) => {
      const url = String(input);
      if (url.includes("/i18n")) return new Response(JSON.stringify({ languages: [{ code: "en", name: "English" }] }), { status: 200 });
      return new Response("{}", { status: 404 });
    });
    const onDone = vi.fn<() => void>();
    const createObjectURL = vi.fn<() => string>(() => "blob:codes");
    const revokeObjectURL = vi.fn<() => void>();
    vi.stubGlobal("URL", { ...URL, createObjectURL, revokeObjectURL });
    const click = vi.fn<() => void>();
    const realCreate = Document.prototype.createElement;
    vi.spyOn(document, "createElement").mockImplementation(function (this: Document, tag: string, options?: ElementCreationOptions) {
      const el = realCreate.call(this, tag, options);
      if (tag === "a") Object.defineProperty(el, "click", { value: click });
      return el;
    });

    render(
      <I18nProvider>
        <BackupCodesPanel codes={["abcde-fghij"]} onDone={onDone} />
      </I18nProvider>,
    );
    fireEvent.click(screen.getByRole("button", { name: /download codes/i }));
    await waitFor(() => expect(click).toHaveBeenCalled());
  });

  it("downloadText writes a plain text blob", () => {
    const createObjectURL = vi.fn<() => string>(() => "blob:x");
    const revokeObjectURL = vi.fn<() => void>();
    vi.stubGlobal("URL", { ...URL, createObjectURL, revokeObjectURL });
    const click = vi.fn<() => void>();
    const realCreate = Document.prototype.createElement;
    vi.spyOn(document, "createElement").mockImplementation(function (this: Document, tag: string, options?: ElementCreationOptions) {
      const el = realCreate.call(this, tag, options);
      if (tag === "a") Object.defineProperty(el, "click", { value: click });
      return el;
    });
    downloadText("hello\n", "codes.txt");
    expect(createObjectURL).toHaveBeenCalled();
    expect(click).toHaveBeenCalled();
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:x");
  });
});
