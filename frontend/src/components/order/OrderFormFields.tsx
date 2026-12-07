import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import type { FormField } from "@/lib/store/orderForms";

/** Renders custom order-form questions (storefront checkout and admin live preview). */
export function OrderFormFields({ fields, answers, onChange, idPrefix = "ff" }: { fields: FormField[]; answers: Record<string, unknown>; onChange: (a: Record<string, unknown>) => void; idPrefix?: string }) {
  const set = (k: string, v: unknown) => onChange({ ...answers, [k]: v });
  const str = (k: string) => (typeof answers[k] === "string" ? (answers[k] as string) : "");
  return (
    <div className="grid gap-3" data-testid="order-form-fields">
      {fields.map((f) => {
        const id = `${idPrefix}-${f.key}`;
        const label = <Label htmlFor={id}>{f.label}{f.required && " *"}</Label>;
        if (f.kind === "checkbox") return <label key={f.key} className="flex items-center gap-2 text-sm"><Checkbox id={id} checked={answers[f.key] === true} onCheckedChange={(v) => set(f.key, v === true)} />{f.label}{f.required && " *"}</label>;
        if (f.kind === "textarea") return <div key={f.key} className="grid gap-2">{label}<Textarea id={id} value={str(f.key)} onChange={(e) => set(f.key, e.target.value)} /></div>;
        if (f.kind === "select") return (
          <div key={f.key} className="grid gap-2">{label}
            <Select value={str(f.key)} onValueChange={(v) => set(f.key, v)}>
              <SelectTrigger id={id} className="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>{f.options.map((o) => <SelectItem key={o} value={o}>{o}</SelectItem>)}</SelectContent>
            </Select>
          </div>
        );
        return <div key={f.key} className="grid gap-2">{label}<Input id={id} type={f.kind === "number" ? "number" : f.kind === "email" ? "email" : "text"} value={str(f.key)} onChange={(e) => set(f.key, f.kind === "number" && e.target.value !== "" ? Number(e.target.value) : e.target.value)} /></div>;
      })}
    </div>
  );
}