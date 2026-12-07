import { ArrowsLeftRightIcon, WarningIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { useMutation } from "@tanstack/react-query";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { api, ApiError } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { showTransferStatus, statusVariant, type Domain, type DomainDetail } from "@/lib/store/domains";

function TransferBadge({ status }: { status?: string | null }) {
  const { tCode } = useI18n();
  const s = status || "pending";
  return <Badge variant={statusVariant(s)}>{tCode(`domains.transfer_status.${s}`)}</Badge>;
}

/** Client banner while an inbound transfer is still pending or has failed. */
export function TransferStatusAlert({
  domainId,
  domain,
  onDone,
}: {
  domainId: string;
  domain: Domain;
  onDone: (r: DomainDetail) => void;
}) {
  const { t, tCode, lang } = useI18n();
  const poll = useMutation({
    mutationFn: () => api<DomainDetail>(`/client/domains/${domainId}/transfer-status`, { method: "POST" }),
    onSuccess: (r) => { onDone(r); toast.success(t("domains.transfer_status_refreshed")); },
    onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  if (!showTransferStatus(domain)) return null;
  const failed = domain.transfer_status === "failed" || domain.status === "failed";
  return (
    <Alert variant={failed ? "destructive" : "default"} data-testid="transfer-status-alert">
      {failed ? <WarningIcon aria-hidden /> : <ArrowsLeftRightIcon aria-hidden />}
      <AlertTitle className="flex flex-wrap items-center gap-2">
        {t(failed ? "domains.transfer_failed_title" : "domains.transfer_pending_title")}
        <TransferBadge status={domain.transfer_status ?? "pending"} />
      </AlertTitle>
      <AlertDescription className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        <span className="break-words">
          {domain.transfer_status_detail || t(failed ? "domains.transfer_failed_desc" : "domains.transfer_pending_desc")}
          {domain.transfer_status_checked_at && (
            <> · {t("domains.transfer_status_checked", { at: formatDateTime(domain.transfer_status_checked_at, lang) })}</>
          )}
        </span>
        <Button size="sm" variant="outline" disabled={poll.isPending} onClick={() => poll.mutate()}>
          {t("domains.transfer_status_refresh")}
        </Button>
      </AlertDescription>
    </Alert>
  );
}

/** Admin card with transfer poll status and refresh. */
export function AdminTransferStatusCard({
  domainId,
  domain,
  onDone,
}: {
  domainId: string;
  domain: Domain;
  onDone: (r: DomainDetail) => void;
}) {
  const { t, tCode, lang } = useI18n();
  const poll = useMutation({
    mutationFn: () => api<DomainDetail>(`/admin/domains/${domainId}/transfer-status`, { method: "POST" }),
    onSuccess: (r) => { onDone(r); toast.success(t("domains.transfer_status_refreshed")); },
    onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  if (domain.kind !== "transfer" && !domain.transfer_status) return null;
  const canPoll = showTransferStatus(domain);
  return (
    <Card data-testid="admin-transfer-status">
      <CardHeader>
        <CardTitle className="flex flex-wrap items-center gap-2">
          {t("domains.transfer_status_title")}
          {domain.transfer_status && <TransferBadge status={domain.transfer_status} />}
        </CardTitle>
        <CardDescription>
          {domain.transfer_status_detail || t("domains.transfer_status_hint")}
          {domain.transfer_status_checked_at && (
            <> · {t("domains.transfer_status_checked", { at: formatDateTime(domain.transfer_status_checked_at, lang) })}</>
          )}
        </CardDescription>
      </CardHeader>
      {canPoll && (
        <CardContent>
          <Button size="sm" variant="outline" disabled={poll.isPending} onClick={() => poll.mutate()}>
            {t("domains.transfer_status_refresh")}
          </Button>
        </CardContent>
      )}
    </Card>
  );
}
