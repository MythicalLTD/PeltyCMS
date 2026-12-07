import { useState } from "react";
import { DownloadSimpleIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";

export function downloadText(text: string, name: string) {
  const url = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  URL.revokeObjectURL(url);
}

function fileBody(codes: string[]) {
  return `# PeltyCMS recovery codes\n# Each code works once. Store this file somewhere safe.\n\n${codes.join("\n")}\n`;
}

/** One-shot backup/recovery code reveal: copy, download once, confirm saved. */
export function BackupCodesPanel({
  codes,
  onDone,
  downloadUrl = "/api/v1/auth/mfa/recovery-codes/download",
}: {
  codes: string[];
  onDone: () => void;
  /** Same-origin one-time download; falls back to a client-side file if it 404s. */
  downloadUrl?: string;
}) {
  const { t, tCode } = useI18n();
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);

  const copy = () => {
    void navigator.clipboard?.writeText(codes.join("\n")).then(() => toast.success(t("mfa.copied")));
  };

  const download = async () => {
    setBusy(true);
    try {
      const res = await fetch(downloadUrl, { credentials: "same-origin", headers: { accept: "text/plain" } });
      if (res.ok) {
        const blob = await res.blob();
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = "peltycms-recovery-codes.txt";
        a.click();
        URL.revokeObjectURL(url);
        toast.success(t("mfa.downloaded"));
        return;
      }
      // Reveal already consumed or expired: still let the user save what they see.
      if (res.status === 404) {
        downloadText(fileBody(codes), "peltycms-recovery-codes.txt");
        toast.success(t("mfa.downloaded"));
        return;
      }
      const data: unknown = await res.json().catch(() => null);
      const code = (data as { error?: { code?: string } } | null)?.error?.code ?? "error.internal";
      throw new ApiError(res.status, code, "");
    } catch (e) {
      if (e instanceof ApiError) toast.error(tCode(e.code));
      else {
        downloadText(fileBody(codes), "peltycms-recovery-codes.txt");
        toast.success(t("mfa.downloaded"));
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="grid gap-3">
      <Alert><AlertDescription>{t("mfa.codes_once")}</AlertDescription></Alert>
      <ul className="grid grid-cols-2 gap-1 font-mono text-sm" aria-label={t("mfa.backup_codes")}>
        {codes.map((c) => <li key={c}>{c}</li>)}
      </ul>
      <div className="flex flex-wrap gap-2">
        <Button type="button" variant="outline" onClick={copy}>{t("mfa.copy")}</Button>
        <Button type="button" variant="outline" disabled={busy} onClick={() => void download()}>
          <DownloadSimpleIcon aria-hidden />{t("mfa.download")}
        </Button>
      </div>
      <div className="flex items-start gap-2">
        <Checkbox id="mfa-codes-saved" checked={saved} onCheckedChange={(v) => setSaved(v === true)} />
        <Label htmlFor="mfa-codes-saved" className="leading-snug font-normal">{t("mfa.saved_confirm")}</Label>
      </div>
      <Button type="button" disabled={!saved} onClick={onDone}>{t("mfa.continue")}</Button>
    </div>
  );
}
