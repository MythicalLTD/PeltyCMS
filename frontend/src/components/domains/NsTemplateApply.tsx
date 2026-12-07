import { useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api, ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";

export type NsTemplate = {
  id: string;
  name: string;
  description: string;
  nameservers: string[];
  sort_order?: number;
  active: boolean;
};

/** Dropdown that loads active NS templates and applies one to a domain. */
export function NsTemplateApply({
  applyPath,
  listPath = "/client/domain-ns-templates",
  disabled,
  onApplied,
  onError,
}: {
  applyPath: string;
  listPath?: string;
  disabled?: boolean;
  onApplied: (detail: unknown) => void;
  onError: (e: unknown) => void;
}) {
  const { t, tCode } = useI18n();
  const [id, setId] = useState("");
  const q = useQuery({
    queryKey: ["domain-ns-templates", listPath],
    queryFn: () => api<{ items: NsTemplate[] }>(listPath),
  });
  const items = (q.data?.items ?? []).filter((x) => x.active !== false);
  const apply = useMutation({
    mutationFn: () => api(applyPath, { method: "POST", body: { template_id: id } }),
    onSuccess: (r) => { onApplied(r); setId(""); },
    onError,
  });
  if (!items.length) return null;
  return (
    <div className="grid gap-2 border-t pt-3">
      <Label>{t("domains.ns_templates_apply")}</Label>
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
        <Select value={id || undefined} onValueChange={setId} disabled={disabled || apply.isPending}>
          <SelectTrigger className="w-full sm:max-w-xs" aria-label={t("domains.ns_templates_apply")}>
            <SelectValue placeholder={t("domains.ns_templates_pick")} />
          </SelectTrigger>
          <SelectContent>
            {items.map((x) => (
              <SelectItem key={x.id} value={x.id}>
                {x.name}
                {x.description ? ` — ${x.description}` : ""}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          type="button"
          variant="outline"
          disabled={disabled || !id || apply.isPending}
          onClick={() => apply.mutate()}
        >
          {t("domains.apply")}
        </Button>
      </div>
      {apply.isError && (
        <p className="text-sm text-destructive">
          {apply.error instanceof ApiError ? tCode(apply.error.code) : t("error.internal")}
        </p>
      )}
    </div>
  );
}
