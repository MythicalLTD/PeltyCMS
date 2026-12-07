import { useMemo, useState } from "react";
import { ArrowDownIcon, ArrowUpIcon, DotsSixVerticalIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { OrderFormFields } from "@/components/order/OrderFormFields";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useI18n } from "@/lib/i18n";
import { fieldsForPreview, reorderFields, splitList, type FieldKind, type FormField } from "@/lib/store/orderForms";

function newField(n: number): FormField {
  return { key: `field${n}`, label: "", kind: "text", required: false, options: [] };
}

/** Drag-reorderable field builder with a live storefront preview. */
export function OrderFormFieldEditor({ fields, fieldKinds, onChange }: { fields: FormField[]; fieldKinds: FieldKind[]; onChange: (fields: FormField[]) => void }) {
  const { t, tCode } = useI18n();
  const [drag, setDrag] = useState<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const [previewAnswers, setPreviewAnswers] = useState<Record<string, unknown>>({});
  const previewFields = useMemo(() => fieldsForPreview(fields, t("order_forms.untitled_field")), [fields, t]);
  const setField = (i: number, patch: Partial<FormField>) => onChange(fields.map((f, j) => (j === i ? { ...f, ...patch } : f)));
  const reorder = (from: number, to: number) => onChange(reorderFields(fields, from, to));

  return (
    <div className="grid gap-4 lg:grid-cols-2" data-testid="order-form-field-editor">
      <div className="grid gap-2">
        <div className="flex items-center justify-between gap-2">
          <Label>{t("order_forms.fields")}</Label>
          <Button type="button" size="sm" variant="outline" onClick={() => onChange([...fields, newField(fields.length + 1)])}><PlusIcon aria-hidden />{t("order_forms.add_field")}</Button>
        </div>
        {fields.length === 0 && <p className="text-sm text-muted-foreground">{t("order_forms.preview_empty")}</p>}
        {fields.map((f, i) => (
          <div
            key={`${f.key}-${i}`}
            data-testid={`order-form-field-row-${i}`}
            onDragOver={(e) => { e.preventDefault(); setOver(i); }}
            onDrop={(e) => { e.preventDefault(); if (drag != null) reorder(drag, i); setDrag(null); setOver(null); }}
            className={`grid gap-2 rounded-md border p-3 sm:grid-cols-[auto_1fr_1fr_9rem_auto] ${over === i && drag != null && drag !== i ? "ring-2 ring-primary" : ""} ${drag === i ? "opacity-50" : ""}`}
          >
            <span draggable onDragStart={() => setDrag(i)} onDragEnd={() => { setDrag(null); setOver(null); }} className="flex cursor-grab items-center self-center text-muted-foreground" aria-label={t("order_forms.drag_field")} data-testid="field-drag-handle"><DotsSixVerticalIcon size={18} /></span>
            <Input aria-label={t("order_forms.field_key")} placeholder={t("order_forms.field_key")} className="font-mono" value={f.key} onChange={(e) => setField(i, { key: e.target.value })} />
            <Input aria-label={t("order_forms.field_label")} placeholder={t("order_forms.field_label")} value={f.label} onChange={(e) => setField(i, { label: e.target.value })} />
            <Select value={f.kind} onValueChange={(v) => setField(i, { kind: v as FieldKind })}>
              <SelectTrigger className="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>{fieldKinds.map((k) => <SelectItem key={k} value={k}>{tCode(`order_forms.kind.${k}`)}</SelectItem>)}</SelectContent>
            </Select>
            <div className="flex items-center gap-1">
              <label className="flex items-center gap-2 text-sm"><Checkbox checked={f.required} onCheckedChange={(v) => setField(i, { required: v === true })} />{t("order_forms.required")}</label>
              <Button type="button" size="icon" variant="ghost" aria-label={t("order_forms.move_up")} disabled={i === 0} onClick={() => reorder(i, i - 1)}><ArrowUpIcon /></Button>
              <Button type="button" size="icon" variant="ghost" aria-label={t("order_forms.move_down")} disabled={i === fields.length - 1} onClick={() => reorder(i, i + 1)}><ArrowDownIcon /></Button>
              <Button type="button" size="icon" variant="ghost" aria-label={t("common.delete")} onClick={() => onChange(fields.filter((_, j) => j !== i))}><TrashIcon aria-hidden /></Button>
            </div>
            {f.kind === "select" && <Input className="sm:col-span-5" placeholder={t("order_forms.field_options")} value={f.options.join(", ")} onChange={(e) => setField(i, { options: splitList(e.target.value, false) })} />}
          </div>
        ))}
      </div>
      <aside className="grid gap-2 rounded-md border bg-muted/30 p-4">
        <div>
          <p className="text-sm font-medium">{t("order_forms.preview")}</p>
          <p className="text-xs text-muted-foreground">{t("order_forms.preview_hint")}</p>
        </div>
        {previewFields.length === 0 ? (
          <p className="text-sm text-muted-foreground">{t("order_forms.preview_empty")}</p>
        ) : (
          <OrderFormFields fields={previewFields} answers={previewAnswers} onChange={setPreviewAnswers} idPrefix="of-preview" />
        )}
      </aside>
    </div>
  );
}