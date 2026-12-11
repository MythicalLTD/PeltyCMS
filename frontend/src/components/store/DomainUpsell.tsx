import { useState } from "react";
import { CheckCircleIcon, GlobeIcon, MagnifyingGlassIcon, XIcon } from "@phosphor-icons/react";
import { useMutation } from "@tanstack/react-query";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { FormError } from "@/components/Field";
import { api, ApiError } from "@/lib/api";
import { formatMoney } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import type { PublicCheck } from "@/lib/store/domains";

/** A domain picked on the order page; registered right after the order (module `domain_upsell`). */
export type UpsellDomain = PublicCheck & { pricing: NonNullable<PublicCheck["pricing"]> };

export function domainOrderPath(name: string, invoiceId: string): string {
  return `/domains?name=${encodeURIComponent(name)}&merge=${encodeURIComponent(invoiceId)}`;
}

/** Order page card: look a name up and add it to the order. */
export function DomainUpsell({ currency, value, onChange }: { currency: string; value: UpsellDomain | null; onChange: (v: UpsellDomain | null) => void }) {
  const { t, tCode, lang } = useI18n();
  const [q, setQ] = useState("");
  const [error, setError] = useState<string | null>(null);
  const check = useMutation({
    mutationFn: () => api<{ supported: boolean; results: PublicCheck[] }>(`/public/domains/check?suggest=true&name=${encodeURIComponent(q.trim().toLowerCase())}&currency=${encodeURIComponent(currency)}`),
    onSuccess: () => setError(null),
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  const results = (check.data?.results ?? []).filter((r): r is UpsellDomain => !!r.pricing).slice(0, 4);
  return (
    <Card data-testid="domain-upsell">
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><GlobeIcon aria-hidden />{t("upsell.domain_title")}</CardTitle>
        <CardDescription>{t("upsell.domain_hint")}</CardDescription>
      </CardHeader>
      <CardContent className="grid gap-3">
        {value ? (
          <div className="flex flex-col gap-2 rounded-md border p-3 sm:flex-row sm:items-center sm:justify-between">
            <span className="flex min-w-0 items-center gap-2 break-all font-medium"><CheckCircleIcon weight="fill" aria-hidden className="shrink-0 text-primary" />{value.name}</span>
            <div className="flex items-center gap-2">
              <span className="text-sm">{t("upsell.domain_price", { price: formatMoney(value.pricing.register_price, value.pricing.currency, lang) })}</span>
              <Button size="sm" variant="outline" onClick={() => onChange(null)}><XIcon aria-hidden />{t("upsell.domain_remove")}</Button>
            </div>
          </div>
        ) : (
          <>
            <form className="flex flex-col gap-2 sm:flex-row" onSubmit={(e) => { e.preventDefault(); if (q.trim()) check.mutate(); }}>
              <Input aria-label={t("domains.search")} placeholder={t("domains.search_placeholder")} value={q} onChange={(e) => setQ(e.target.value)} />
              <Button type="submit" variant="outline" disabled={check.isPending || !q.trim()}><MagnifyingGlassIcon aria-hidden />{t("domains.check")}</Button>
            </form>
            <FormError message={error} />
            {check.data && !check.data.supported && <p className="text-sm text-muted-foreground">{t("error.tld_unsupported")}</p>}
            {results.map((r) => (
              <div key={r.name} className="flex flex-col gap-2 rounded-md border p-3 sm:flex-row sm:items-center sm:justify-between">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                  <span className="break-all font-medium">{r.name}</span>
                  <Badge variant={r.available ? "default" : "outline"}>{r.available ? t("domains.available") : t("domains.taken")}</Badge>
                </div>
                {r.available && (
                  <div className="flex items-center gap-2">
                    <span className="text-sm">{t("upsell.domain_price", { price: formatMoney(r.pricing.register_price, r.pricing.currency, lang) })}</span>
                    <Button size="sm" onClick={() => onChange(r)}>{t("upsell.domain_add")}</Button>
                  </div>
                )}
              </div>
            ))}
          </>
        )}
        <p className="text-xs text-muted-foreground">{t("upsell.domain_after")}</p>
      </CardContent>
    </Card>
  );
}
