import { useRef, useState } from "react";
import {
  CodeIcon, EyeIcon, LinkSimpleIcon, ListBulletsIcon, PencilSimpleIcon,
  TextBIcon, TextHIcon, TextItalicIcon,
} from "@phosphor-icons/react";
import { MarkdownSafe } from "@/components/MarkdownSafe";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { applyMdAction, type MdAction } from "@/lib/support/mdEditor";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";

const ACTIONS: { id: MdAction; icon: typeof TextBIcon; label: TranslationKey }[] = [
  { id: "bold", icon: TextBIcon, label: "content.md_bold" },
  { id: "italic", icon: TextItalicIcon, label: "content.md_italic" },
  { id: "heading", icon: TextHIcon, label: "content.md_heading" },
  { id: "list", icon: ListBulletsIcon, label: "content.md_list" },
  { id: "link", icon: LinkSimpleIcon, label: "content.md_link" },
  { id: "code", icon: CodeIcon, label: "content.md_code" },
];

/** Markdown body field with a formatting toolbar and write/preview switch. */
export function MarkdownBodyEditor({
  id,
  label,
  value,
  onChange,
  rows = 12,
  required,
}: {
  id: string;
  label: string;
  value: string;
  onChange: (next: string) => void;
  rows?: number;
  required?: boolean;
}) {
  const { t } = useI18n();
  const ref = useRef<HTMLTextAreaElement>(null);
  const [mode, setMode] = useState<"write" | "preview">("write");

  const run = (action: MdAction) => {
    const el = ref.current;
    const start = el?.selectionStart ?? value.length;
    const end = el?.selectionEnd ?? start;
    const next = applyMdAction(value, start, end, action);
    onChange(next.value);
    setMode("write");
    requestAnimationFrame(() => {
      const box = ref.current;
      if (!box) return;
      box.focus();
      box.setSelectionRange(next.start, next.end);
    });
  };

  return (
    <div className="flex flex-col gap-2" data-testid="markdown-body-editor">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Label htmlFor={id}>{label}</Label>
        <div className="flex items-center gap-1">
          <Button
            type="button"
            size="sm"
            variant={mode === "write" ? "secondary" : "ghost"}
            aria-pressed={mode === "write"}
            onClick={() => setMode("write")}
          >
            <PencilSimpleIcon aria-hidden />{t("content.md_write")}
          </Button>
          <Button
            type="button"
            size="sm"
            variant={mode === "preview" ? "secondary" : "ghost"}
            aria-pressed={mode === "preview"}
            onClick={() => setMode("preview")}
          >
            <EyeIcon aria-hidden />{t("content.md_preview")}
          </Button>
        </div>
      </div>
      <div className="flex flex-wrap gap-1 rounded-md border bg-muted/30 p-1" role="toolbar" aria-label={t("content.md_toolbar")}>
        {ACTIONS.map((a) => (
          <Button
            key={a.id}
            type="button"
            size="icon"
            variant="ghost"
            className="size-8"
            aria-label={t(a.label)}
            disabled={mode === "preview"}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => run(a.id)}
          >
            <a.icon aria-hidden />
          </Button>
        ))}
      </div>
      {mode === "write" ? (
        <Textarea
          id={id}
          ref={ref}
          rows={rows}
          value={value}
          required={required}
          onChange={(e) => onChange(e.target.value)}
          aria-describedby={`${id}-hint`}
        />
      ) : (
        <div
          id={id}
          role="region"
          aria-label={t("content.md_preview")}
          className="min-h-40 rounded-md border bg-background px-3 py-2 text-sm leading-7"
          data-testid="markdown-preview"
        >
          {value.trim() ? (
            <MarkdownSafe source={value} className="space-y-2 text-foreground [&_h1]:text-xl [&_h2]:text-lg [&_h3]:text-base" />
          ) : (
            <p className="text-muted-foreground">{t("content.md_preview_empty")}</p>
          )}
        </div>
      )}
      <p id={`${id}-hint`} className="text-xs text-muted-foreground">{t("content.md_hint")}</p>
    </div>
  );
}
