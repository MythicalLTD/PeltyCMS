import { Button } from "@/components/ui/button";
import type { DialogDraft } from "@/lib/drafts";
import { useI18n } from "@/lib/i18n";

const SAVE_KEYS = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? "") ? "⌘S" : "Ctrl+S";

/** Footer line of a dialog that keeps drafts: what happened to the input, or how to save from the keyboard. */
export function DraftNotice({ draft }: { draft: DialogDraft }) {
  const { t } = useI18n();
  return (
    <div className="flex min-h-9 flex-wrap items-center text-sm text-muted-foreground sm:mr-auto">
      <output className={draft.status === "idle" ? undefined : "mr-2"}>{draft.status === "restored" ? t("draft.restored") : draft.status === "saved" ? t("draft.saved") : ""}</output>
      {draft.status === "idle"
        ? <span className="pointer-coarse:hidden">{t("draft.shortcut", { keys: SAVE_KEYS })}</span>
        : <Button type="button" data-draft-discard variant="link" size="sm" className="h-auto px-0 pointer-coarse:min-h-11" onClick={draft.discard}>{t("draft.discard")}</Button>}
    </div>
  );
}
