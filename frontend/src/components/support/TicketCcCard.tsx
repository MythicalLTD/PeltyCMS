import { useState } from "react";
import { PlusIcon, TrashIcon } from "@phosphor-icons/react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FormError } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { api, ApiError } from "@/lib/api";
import { useI18n } from "@/lib/i18n";

interface CcItem {
  email: string;
  added_by: string | null;
  added_at: string;
}

function useErr() {
  const { t, tCode } = useI18n();
  const [error, setError] = useState<string | null>(null);
  const onError = (e: unknown) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  return { error, setError, onError };
}

/** Manage free-form CC emails that get ticket reply notifications. */
export function TicketCcCard({ ticketId, area }: { ticketId: string; area: "admin" | "client" }) {
  const { t } = useI18n();
  const qc = useQueryClient();
  const base = area === "admin" ? `/admin/tickets/${ticketId}/cc` : `/client/tickets/${ticketId}/cc`;
  const key = [area, "ticket-cc", ticketId];
  const { data } = useQuery({
    queryKey: key,
    queryFn: () => api<{ items: CcItem[] }>(base),
  });
  const [email, setEmail] = useState("");
  const { error, setError, onError } = useErr();
  const refresh = (items: CcItem[]) => qc.setQueryData(key, { items });
  const add = useMutation({
    mutationFn: () => api<{ items: CcItem[] }>(base, { method: "POST", body: { email } }),
    onSuccess: (r) => {
      setEmail("");
      setError(null);
      refresh(r.items);
    },
    onError,
  });
  const remove = useMutation({
    mutationFn: (addr: string) =>
      api<{ items: CcItem[] }>(`${base}/${encodeURIComponent(addr)}`, { method: "DELETE" }),
    onSuccess: (r) => {
      setError(null);
      refresh(r.items);
    },
    onError,
  });
  const items = data?.items ?? [];
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("tickets.cc_title")}</CardTitle>
        <CardDescription>{t("tickets.cc_hint")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-3">
        <FormError message={error} />
        <ul className="grid gap-2">
          {items.length === 0 && (
            <li className="text-sm text-muted-foreground">{t("tickets.cc_empty")}</li>
          )}
          {items.map((x) => (
            <li key={x.email} className="flex items-center justify-between gap-2 text-sm">
              <span className="min-w-0 truncate font-medium">{x.email}</span>
              <Button
                size="sm"
                variant="ghost"
                aria-label={t("common.delete")}
                disabled={remove.isPending}
                onClick={() => remove.mutate(x.email)}
              >
                <TrashIcon aria-hidden />
              </Button>
            </li>
          ))}
        </ul>
        <form
          className="flex flex-col gap-2 sm:flex-row"
          onSubmit={(e) => {
            e.preventDefault();
            if (email.trim()) add.mutate();
          }}
        >
          <Input
            type="email"
            required
            maxLength={254}
            placeholder={t("tickets.cc_placeholder")}
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            aria-label={t("tickets.cc_placeholder")}
          />
          <Button type="submit" disabled={add.isPending || !email.trim()}>
            <PlusIcon aria-hidden />
            {t("tickets.cc_add")}
          </Button>
        </form>
      </CardContent>
    </Card>
  );
}
