import { useState } from "react";
import { ArrowClockwiseIcon, PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { FormError } from "@/components/Field";
import { api, ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import { type DsOption, type DsRecord, type DnssecState } from "@/lib/store/domains";

const emptyRow = (): DsRecord => ({ key_tag: 0, algorithm: 13, digest_type: 2, digest: "" });

/** DNSSEC enable/disable + DS record editor (WHMCS-parity). `base` is `/client/domains/{id}` or `/admin/domains/{id}`. */
export function DnssecEditor({
  base,
  disabled,
  showSync,
  domainQueryKey,
}: {
  base: string;
  disabled?: boolean;
  /** Staff: pull DS records from the registrar. */
  showSync?: boolean;
  domainQueryKey?: readonly unknown[];
}) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const key = ["dnssec", base];
  const { data, error: loadErr, isLoading } = useQuery({
    queryKey: key,
    queryFn: () => api<DnssecState>(`${base}/dnssec`),
    enabled: !disabled,
    retry: false,
  });
  const [enabled, setEnabled] = useState(false);
  const [rows, setRows] = useState<DsRecord[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [seen, setSeen] = useState(data);
  if (data !== seen) {
    setSeen(data);
    if (data !== undefined) {
      setEnabled(data.enabled);
      setRows(data.items);
    }
  }
  const afterSave = (r: DnssecState) => {
    qc.setQueryData(key, r);
    setEnabled(r.enabled);
    setRows(r.items);
    setError(null);
    if (domainQueryKey) void qc.invalidateQueries({ queryKey: domainQueryKey });
  };
  const save = useMutation({
    mutationFn: () =>
      api<DnssecState>(`${base}/dnssec`, {
        method: "PUT",
        body: {
          enabled,
          records: rows.map((r) => ({
            key_tag: Number(r.key_tag) || 0,
            algorithm: Number(r.algorithm) || 13,
            digest_type: Number(r.digest_type) || 2,
            digest: String(r.digest || "").trim(),
          })),
        },
      }),
    onSuccess: afterSave,
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const toggle = useMutation({
    mutationFn: (v: boolean) => api<DnssecState>(`${base}/dnssec`, { method: "PUT", body: { enabled: v, records: v ? undefined : [] } }),
    onSuccess: afterSave,
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const pull = useMutation({
    mutationFn: () => api<DnssecState>(`${base}/dnssec/sync`, { method: "POST" }),
    onSuccess: afterSave,
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  if (disabled) return <p className="text-sm text-muted-foreground">{t("domains.dnssec_inactive")}</p>;
  if (isLoading) return <p className="text-sm text-muted-foreground">{t("common.loading")}</p>;
  if (loadErr) return <FormError message={loadErr instanceof ApiError ? tCode(loadErr.code) : t("error.internal")} />;
  const algs: DsOption[] = data?.algorithms ?? [];
  const digests: DsOption[] = data?.digest_types ?? [];
  const set = (i: number, p: Partial<DsRecord>) => setRows(rows.map((r, j) => (j === i ? { ...r, ...p } : r)));
  return (
    <div className="grid gap-4">
      <FormError message={error} />
      <div className="flex items-center justify-between gap-2">
        <div className="grid gap-1">
          <Label htmlFor="dnssec-on">{t("domains.dnssec")}</Label>
          <p className="text-xs text-muted-foreground">{t("domains.dnssec_hint")}</p>
          {data?.can_sync === false && <p className="text-xs text-muted-foreground">{t("domains.dnssec_local_hint")}</p>}
        </div>
        <Switch
          id="dnssec-on"
          checked={enabled}
          disabled={toggle.isPending || save.isPending}
          onCheckedChange={(v) => toggle.mutate(v)}
        />
      </div>
      {showSync && data?.can_sync && (
        <Button type="button" variant="outline" className="w-fit" disabled={pull.isPending} onClick={() => pull.mutate()}>
          <ArrowClockwiseIcon aria-hidden />
          {t("domains.dnssec_sync")}
        </Button>
      )}
      {enabled && (
        <form
          className="grid gap-3"
          onSubmit={(e) => {
            e.preventDefault();
            save.mutate();
          }}
        >
          <p className="text-sm font-medium">{t("domains.ds_records")}</p>
          {rows.length === 0 && <p className="text-sm text-muted-foreground">{t("domains.ds_empty")}</p>}
          {rows.map((r, i) => (
            <div key={i} className="grid grid-cols-2 gap-2 border-b pb-3 sm:grid-cols-[6rem_1fr_1fr_2fr_auto] sm:border-0 sm:pb-0">
              <Input
                aria-label={t("domains.ds_key_tag")}
                inputMode="numeric"
                placeholder={t("domains.ds_key_tag")}
                value={String(r.key_tag)}
                onChange={(e) => set(i, { key_tag: Number(e.target.value.replace(/\D/g, "")) })}
              />
              <Select value={String(r.algorithm)} onValueChange={(v) => set(i, { algorithm: Number(v) })}>
                <SelectTrigger className="w-full" aria-label={t("domains.ds_algorithm")}>
                  <SelectValue placeholder={t("domains.ds_algorithm")} />
                </SelectTrigger>
                <SelectContent>
                  {algs.map((a) => (
                    <SelectItem key={a.value} value={String(a.value)}>
                      {a.value}: {a.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <Select value={String(r.digest_type)} onValueChange={(v) => set(i, { digest_type: Number(v) })}>
                <SelectTrigger className="w-full" aria-label={t("domains.ds_digest_type")}>
                  <SelectValue placeholder={t("domains.ds_digest_type")} />
                </SelectTrigger>
                <SelectContent>
                  {digests.map((a) => (
                    <SelectItem key={a.value} value={String(a.value)}>
                      {a.value}: {a.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <Input
                className="col-span-2 font-mono text-xs sm:col-span-1"
                aria-label={t("domains.ds_digest")}
                placeholder={t("domains.ds_digest")}
                value={r.digest}
                onChange={(e) => set(i, { digest: e.target.value })}
              />
              <Button type="button" size="icon" variant="ghost" aria-label={t("common.delete")} onClick={() => setRows(rows.filter((_, j) => j !== i))}>
                <TrashIcon aria-hidden />
              </Button>
            </div>
          ))}
          <div className="flex flex-wrap gap-2">
            <Button type="button" variant="outline" disabled={rows.length >= 20} onClick={() => setRows([...rows, emptyRow()])}>
              <PlusIcon aria-hidden />
              {t("domains.ds_add")}
            </Button>
            <Button type="submit" disabled={save.isPending}>
              {t("common.save")}
            </Button>
          </div>
        </form>
      )}
    </div>
  );
}