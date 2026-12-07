import { VerifySecurityAnswerCard } from "@/components/account/SecurityQuestions";
import { Replaceable } from "@/components/plugin-ui/AddonSlots";
import { invoiceLabel } from "@/lib/billing/billing";
import { useEffect } from "react";
import { useParams, Link, useSearchParams } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowClockwiseIcon, GlobeIcon, LifebuoyIcon, PushPinIcon } from "@phosphor-icons/react";
import { PageHeader } from "@/components/PageHeader";
import { ClientDocumentsPanel } from "@/components/clients/ClientDocumentsPanel";
import { CustomerKycDialog } from "./Kyc";
import { ResponsiveTable } from "@/components/ResponsiveTable";
import { Button } from "@/components/ui/button";
import { useMe } from "@/lib/auth";

import { WorkspaceOverview, BoundedListNotice } from "@/components/customer-workspace/WorkspaceOverview";
import { WorkspaceActivity } from "@/components/customer-workspace/WorkspaceActivity";
import { WorkspaceNotes } from "@/components/customer-workspace/WorkspaceNotes";
import { StaffFollowUps } from "@/pages/admin/clients/ClientExtras";
import { WORKSPACE_TABS, activityKey, canViewTab, effectiveAccess, selectedTab, tabSearch, workspaceKey, type CustomerWorkspace, type WorkspaceTab } from "@/lib/admin/customerWorkspace";
import { StatusBadge } from "@/components/StatusBadge";
import { CreditDialog } from "@/components/billing/CreditDialog";
import { BillingContactEditButton } from "@/components/billing/BillingContactEdit";
import { ClientAccountActions } from "@/components/account/ClientAccountActions";
import { SendCustomerEmail } from "@/components/account/SendCustomerEmail";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { api } from "@/lib/api";
import { formatDate, formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";
import { displayName } from "@/lib/admin/clientSummary";
import { notePinBody, notePinPath } from "./clientNotePin";

/** A keyed workspace prevents drafts, pagination, and old customer data crossing identities. */
export function AdminClientSummaryPage() {
  const { id = "" } = useParams();
  return <CustomerWorkspacePage key={id} id={id} />;
}

function CustomerWorkspacePage({ id }: { id: string }) {
  const { t, tCode, lang } = useI18n();
  const me = useMe();
  const qc = useQueryClient();
  const [search, setSearch] = useSearchParams();
  const permissions = me.data?.permissions ?? [];
  const canRead = permissions.includes("customers.manage") || permissions.includes("customers.read");
  const q = useQuery({ queryKey: [...workspaceKey(id), permissions], enabled: !!id && canRead, retry: false, queryFn: () => api<CustomerWorkspace>(`/admin/customers/${encodeURIComponent(id)}/workspace`) });
  const access = q.data ? effectiveAccess(q.data.access, permissions) : null;
  const tab = access ? selectedTab(search, access) : "overview";
  useEffect(() => {
    if (access && search.has("tab") && search.get("tab") !== tab) setSearch(tabSearch(search, tab), { replace: true });
  }, [access, tab, search, setSearch]);
  const refresh = () => Promise.all([qc.invalidateQueries({ queryKey: workspaceKey(id) }), qc.invalidateQueries({ queryKey: activityKey(id) })]);
  if (me.isError || (me.isSuccess && !canRead)) return <p role="alert">{tCode("workspace.no_access")}</p>;
  if (q.isError && !q.data) return <div role="alert" className="grid gap-3"><p>{tCode("workspace.load_error")}</p><Button variant="outline" className="justify-self-start" onClick={() => void q.refetch()}>{tCode("workspace.retry")}</Button></div>;
  if (!q.data || !access) return <Skeleton className="h-64" />;
  const d = { ...q.data, access };
  const c = d.customer;
  const manage = access.manage_customer;
  const mergeableInvoices = d.invoices.filter((x) => x.status === "unpaid" && Number(x.amount_paid) === 0 && x.kind === "invoice");
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <div className="sticky top-0 z-10 rounded-xl border bg-background/95 p-4 shadow-sm backdrop-blur">
        <PageHeader title={displayName(c)} description={<span className="flex flex-wrap items-center gap-2"><span className="break-all">{c.email}</span><StatusBadge status={c.status} />{c.email_verified_at === null && <Badge variant="outline">{t("admin.users.unverified")}</Badge>}{!manage && <Badge variant="secondary">{tCode("workspace.read_only")}</Badge>}</span>} actions={<div className="flex flex-wrap gap-2"><Button variant="outline" size="sm" disabled={q.isFetching} onClick={() => void refresh()}><ArrowClockwiseIcon className={q.isFetching ? "animate-spin" : ""} />{tCode("workspace.refresh")}</Button>{manage && <><ClientAccountActions customerId={c.id} closed={c.status === "closed"} ownerUserId={c.owner_user_id} emailVerifiedAt={c.email_verified_at} /><CustomerKycDialog customerId={c.id} label={tCode("workspace.kyc")} /></>}{access.finance && access.manage_customer && <CreditDialog customerId={c.id} currency={c.currency} />}</div>} />
        <div className="mt-3 flex flex-wrap gap-x-5 gap-y-1 text-xs text-muted-foreground">{c.organization && <span>{c.organization}</span>}{c.phone && <span>{c.phone}</span>}<span>{c.country}</span><span>{tCode("workspace.customer_since")} {formatDate(c.created_at, lang)}</span>{access.services && <span>{d.counts.services_active} / {d.counts.services_total} {tCode("workspace.active_services")}</span>}{access.support && <span>{d.counts.tickets_open} {tCode("workspace.open_tickets")}</span>}</div>
      </div>
      {q.isError && <div role="alert" className="flex items-center gap-3 text-sm text-destructive">{tCode("workspace.refresh_error")}<Button variant="outline" size="sm" onClick={() => void refresh()}>{tCode("workspace.retry")}</Button></div>}
      <Tabs value={tab} activationMode="manual" onValueChange={v => { if (v !== tab) setSearch(tabSearch(search, v as WorkspaceTab)); }} className="min-w-0">
        <div className="overflow-x-auto pb-1"><TabsList aria-label={tCode("workspace.sections")}>{WORKSPACE_TABS.filter(k => canViewTab(k, access)).map(k => <TabsTrigger key={k} value={k}>{tCode(`workspace.tab.${k}`)}</TabsTrigger>)}</TabsList></div>
        {tab === "overview" && <TabsContent value="overview" className="grid gap-6 pt-2"><Replaceable section="stats" ctx={{ customer_id: c.id, status: c.status }}><WorkspaceOverview data={d} search={search} /></Replaceable><WorkspaceActivity key={JSON.stringify(access)} customerId={c.id} access={access} /></TabsContent>}
        {tab !== "overview" && <BoundedListNotice meta={d.meta[tab === "operations" ? "failures" : tab]} />}
        {tab === "summary" && <TabsContent value="summary" className="grid gap-4 pt-2 lg:grid-cols-2"><Replaceable section="tab-summary" ctx={{ customer_id: c.id, status: c.status }}>
          <Card><CardHeader><CardTitle>{t("client.tab.profile")}</CardTitle></CardHeader>
            <CardContent className="grid gap-1 text-sm">
              {[c.organization, `${c.address_line1} ${c.address_line2}`.trim(), `${c.postal_code} ${c.city}`.trim(), `${c.region} ${c.country}`.trim(), c.phone, c.tax_id].filter((x) => x && x.trim()).map((x, i) => <div key={i}>{x}</div>)}
              <div className="text-muted-foreground">{t("admin.users.created")}: {formatDate(c.created_at, lang)}</div>
            </CardContent>
          </Card>
          {manage && <VerifySecurityAnswerCard customerId={c.id} />}
          <ClientLoginHistoryCard customerId={c.id} />
          <Card><CardHeader><CardTitle>{t("client.tab.notes")}</CardTitle></CardHeader>
            <CardContent className="grid gap-2 text-sm">
              {d.notes.filter((n) => n.sticky).length === 0 ? <span className="text-muted-foreground">-</span> : d.notes.filter((n) => n.sticky).map((n) => <p key={n.id} className="whitespace-pre-wrap rounded-md border p-2">{n.body}</p>)}
            </CardContent>
          </Card>
          {manage && (
            <Card className="lg:col-span-2">
              <CardHeader><CardTitle>{t("client_documents.files")}</CardTitle></CardHeader>
              <CardContent><ClientDocumentsPanel customerId={c.id} /></CardContent>
            </Card>
          )}
        </Replaceable></TabsContent>}
        {tab === "contacts" && <TabsContent value="contacts" className="pt-2"><Replaceable section="tab-contacts" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.contacts} rowKey={(x) => x.id} columns={[
            { header: t("billing.name"), cell: (x) => x.name, primary: true },
            { header: t("admin.users.email"), cell: (x) => x.email },
            { header: t("client.phone"), cell: (x) => x.phone || "-" },
            { header: "", cell: (x) => (
              <div className="flex items-center gap-1">
                {x.is_billing ? <Badge variant="secondary">{t("client.billing_contact")}</Badge> : null}
                {manage && <BillingContactEditButton customerId={c.id} contact={x} />}
              </div>
            ) },
          ]} />
          {manage && <SubAccountsCard customerId={d.customer.id} />}
        </Replaceable></TabsContent>}
        {tab === "services" && access.services && <TabsContent value="services" className="pt-2"><Replaceable section="tab-services" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.services} rowKey={(x) => x.id} columns={[
            { header: t("client.product"), cell: (x) => <Link className="hover:underline" to={`/admin/services?q=${x.id}`}>{x.product}</Link>, primary: true },
            { header: t("client.amount"), cell: (x) => `${x.amount} ${x.currency} / ${tCode(`cycle.${x.cycle}`)}` },
            { header: t("client.next_due"), cell: (x) => formatDate(x.next_due_date, lang) },
            { header: t("billing.status"), cell: (x) => <StatusBadge status={x.status} /> },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "domains" && access.services && <TabsContent value="domains" className="pt-2"><Replaceable section="tab-domains" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.domains} rowKey={(x) => x.id} emptyIcon={GlobeIcon} columns={[
            { header: t("client.domain"), cell: (x) => <Link className="hover:underline" to={`/admin/domains/${x.id}`}>{x.name}</Link>, primary: true },
            { header: t("client.expires"), cell: (x) => formatDate(x.expires_on, lang) },
            { header: t("billing.status"), cell: (x) => <StatusBadge status={x.status} /> },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "invoices" && access.finance && <TabsContent value="invoices" className="flex flex-col gap-3 pt-2"><Replaceable section="tab-invoices" ctx={{ customer_id: c.id, status: c.status }}>
          {mergeableInvoices.length >= 2 && mergeableInvoices[0] && (
            <p className="text-sm text-muted-foreground">
              {t("invoice_ops.merge_from_customer")}{" "}
              <Link className="underline underline-offset-2" to={`/admin/invoices/${mergeableInvoices[0].id}`}>{t("invoice_ops.merge_open_first")}</Link>
            </p>
          )}
          <ResponsiveTable rows={d.invoices} rowKey={(x) => x.id} columns={[
            { header: t("billing.number"), cell: (x) => <Link className="tabular-nums hover:underline" to={`/admin/invoices/${x.id}`}>{invoiceLabel(x, t)}</Link>, primary: true },
            { header: t("client.amount"), cell: (x) => `${x.total} ${x.currency}` },
            { header: t("client.due"), cell: (x) => formatDate(x.due_at, lang) },
            { header: t("billing.status"), cell: (x) => <StatusBadge status={x.status} /> },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "transactions" && access.finance && <TabsContent value="transactions" className="flex flex-col gap-4 pt-2"><Replaceable section="tab-transactions" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.transactions} rowKey={(x) => x.id} columns={[
            { header: t("client.date"), cell: (x) => formatDateTime(x.created_at, lang), primary: true },
            { header: t("client.gateway"), cell: (x) => x.gateway },
            { header: t("client.reference"), cell: (x) => <span className="font-mono text-xs">{x.provider_ref ?? "-"}</span> },
            { header: t("client.amount"), cell: (x) => `${x.amount} ${x.currency}` },
            { header: t("billing.status"), cell: (x) => <StatusBadge status={x.status} /> },
          ]} />
          <h2 className="text-sm font-semibold">{tCode("workspace.refunds")}</h2>
          <BoundedListNotice meta={d.meta.refunds} />
          <ResponsiveTable rows={d.refunds} rowKey={x => x.id} columns={[
            { header: t("client.date"), cell: x => formatDateTime(x.created_at, lang), primary: true },
            { header: t("billing.number"), cell: x => <Link className="hover:underline" to={`/admin/invoices/${x.invoice_id}`}>{x.invoice_id}</Link> },
            { header: t("client.amount"), cell: x => `${x.amount} ${x.currency}` },
            { header: t("billing.status"), cell: x => <StatusBadge status={x.status} /> },
            { header: tCode("workspace.refund_destination"), cell: x => tCode(x.to_credit ? "workspace.credit" : "workspace.original_payment") },
          ]} />
          <h2 className="text-sm font-semibold">{tCode("workspace.credit_ledger")}</h2>
          <BoundedListNotice meta={d.meta.credit_ledger} />
          <ResponsiveTable rows={d.credit_ledger} rowKey={(x) => x.id} columns={[
            { header: t("client.date"), cell: (x) => formatDateTime(x.created_at, lang), primary: true },
            { header: t("client.stat.credit"), cell: (x) => `${x.amount} ${x.currency}` },
            { header: t("credit.kind_col"), cell: (x) => tCode(`credit.kind.${x.kind}`) },
            { header: t("credit.reason"), cell: (x) => x.note || "-" },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "tickets" && access.support && <TabsContent value="tickets" className="pt-2"><Replaceable section="tab-tickets" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.tickets} rowKey={(x) => x.id} emptyIcon={LifebuoyIcon} columns={[
            { header: "#", cell: (x) => <Link className="tabular-nums hover:underline" to={`/admin/tickets/${x.id}`}>{x.number}</Link>, primary: true },
            { header: t("client.subject"), cell: (x) => x.subject },
            { header: t("client.last_reply"), cell: (x) => formatDateTime(x.last_reply_at, lang) },
            { header: t("billing.status"), cell: (x) => <StatusBadge status={x.status} /> },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "notes" && <TabsContent value="notes" className="grid gap-2 pt-2"><Replaceable section="tab-notes" ctx={{ customer_id: c.id, status: c.status }}>
          {manage && <WorkspaceNotes customerId={c.id} />}
          {d.notes.length === 0 ? <p className="text-sm text-muted-foreground">-</p> : d.notes.map((n) => (
            <WorkspaceNoteCard key={n.id} customerId={c.id} note={n} manage={manage} lang={lang} onChanged={refresh} />
          ))}
          {manage && (
            <Card>
              <CardHeader><CardTitle>{t("todos.followups")}</CardTitle></CardHeader>
              <CardContent><StaffFollowUps customerId={c.id} compact /></CardContent>
            </Card>
          )}
        </Replaceable></TabsContent>}
        {tab === "chats" && access.support && <TabsContent value="chats" className="pt-2"><Replaceable section="tab-chats" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.chats} rowKey={x => x.id} columns={[
            { header: t("client.date"), cell: x => <Link className="hover:underline" to={`/admin/live-chat?session=${encodeURIComponent(x.id)}&status=${x.status === "closed" ? "closed" : "open"}`}>{formatDateTime(x.created_at, lang)}</Link>, primary: true },
            { header: tCode("workspace.last_message"), cell: x => formatDateTime(x.last_message_at, lang) },
            { header: t("billing.status"), cell: x => <StatusBadge status={x.status} /> },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "emails" && <TabsContent value="emails" className="pt-2"><Replaceable section="tab-emails" ctx={{ customer_id: c.id, status: c.status }}>
          {manage && <div className="mb-3 flex flex-wrap justify-end gap-2"><SendCustomerEmail customerId={c.id} onSent={() => void refresh()} /></div>}
          <ResponsiveTable rows={d.emails} rowKey={x => x.id} columns={[
            { header: t("client.date"), cell: x => formatDateTime(x.created_at, lang), primary: true },
            { header: t("client.subject"), cell: x => x.subject || tCode("workspace.kind.email") },
            { header: tCode("workspace.template"), cell: x => x.template || "-" },
            { header: t("billing.status"), cell: x => <StatusBadge status={x.status} /> },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "operations" && access.operations && access.services && <TabsContent value="operations" className="pt-2"><Replaceable section="tab-operations" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.failures} rowKey={x => x.id} columns={[
            { header: tCode("workspace.job"), cell: x => <span className="font-mono text-xs">{x.id}</span>, primary: true },
            { header: tCode("workspace.service"), cell: x => <Link className="hover:underline" to={`/admin/services?q=${encodeURIComponent(x.service_id)}`}>{x.service_id}</Link> },
            { header: t("client.date"), cell: x => formatDateTime(x.created_at, lang) },
            { header: t("billing.status"), cell: x => <StatusBadge status={x.status} /> },
          ]} />
        </Replaceable></TabsContent>}
        {tab === "log" && access.audit && <TabsContent value="log" className="pt-2"><Replaceable section="tab-log" ctx={{ customer_id: c.id, status: c.status }}>
          <ResponsiveTable rows={d.log} rowKey={(x) => x.id} columns={[
            { header: t("client.date"), cell: (x) => formatDateTime(x.created_at, lang), primary: true },
            { header: t("client.action"), cell: (x) => <span className="font-mono text-xs">{x.action}</span> },
            { header: t("client.actor"), cell: (x) => x.actor ?? "-" },
            { header: "IP", cell: (x) => x.ip ?? "-" },
          ]} />
        </Replaceable></TabsContent>}
      </Tabs>
    </div>
  );
}

function WorkspaceNoteCard({
  customerId,
  note,
  manage,
  lang,
  onChanged,
}: {
  customerId: string;
  note: { id: string; body: string; sticky: boolean; created_at: string; author: string | null };
  manage: boolean;
  lang: string;
  onChanged: () => void | Promise<unknown>;
}) {
  const { t } = useI18n();
  const pin = useMutation({
    mutationFn: () => api(notePinPath(customerId, note.id), { method: "PUT", body: notePinBody(!note.sticky) }),
    onSuccess: () => void onChanged(),
  });
  return (
    <Card className={note.sticky ? "border-primary/40" : undefined}>
      <CardContent className="pt-6 text-sm">
        <div className="mb-2 flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
          <span className="flex flex-wrap items-center gap-2">
            {note.sticky && <Badge variant="secondary"><PushPinIcon aria-hidden />{t("notes.pinned")}</Badge>}
            <span>{note.author ?? "-"} · {formatDateTime(note.created_at, lang)}</span>
          </span>
          {manage && (
            <Button size="icon" variant={note.sticky ? "secondary" : "ghost"} aria-label={note.sticky ? t("notes.unpin") : t("notes.sticky")} disabled={pin.isPending} onClick={() => pin.mutate()}>
              <PushPinIcon aria-hidden />
            </Button>
          )}
        </div>
        <p className="whitespace-pre-wrap">{note.body}</p>
      </CardContent>
    </Card>
  );
}

interface SubAccountRow { id: string; email: string; name: string; permissions: string[]; created_at: string }
interface LoginHistoryRow { id: string; ip: string | null; user_agent: string | null; created_at: string }

/** WHMCS Login History: successful client sign-ins with IP and device. */
function ClientLoginHistoryCard({ customerId }: { customerId: string }) {
  const { t, lang } = useI18n();
  const q = useQuery({ queryKey: ["admin", "customer", customerId, "login-history"], queryFn: () => api<{ items: LoginHistoryRow[] }>(`/admin/customers/${customerId}/login-history?limit=50`) });
  return (
    <Card>
      <CardHeader><CardTitle>{t("account.login_history")}</CardTitle></CardHeader>
      <CardContent>
        {q.isLoading ? <Skeleton className="h-16" /> : (q.data?.items.length ?? 0) === 0 ? <p className="text-sm text-muted-foreground">{t("account.login_history_empty")}</p> : (
          <ResponsiveTable rows={q.data!.items} rowKey={(x) => x.id} columns={[
            { header: t("account.when"), cell: (x) => formatDateTime(x.created_at, lang), primary: true },
            { header: "IP", cell: (x) => <span className="font-mono text-xs">{x.ip ?? "-"}</span> },
            { header: t("account.device"), cell: (x) => <span className="line-clamp-1 text-xs text-muted-foreground" title={x.user_agent ?? undefined}>{x.user_agent ?? "-"}</span> },
          ]} />
        )}
      </CardContent>
    </Card>
  );
}

/** WHMCS "Users": client sub-accounts with their own login and granted areas. */
function SubAccountsCard({ customerId }: { customerId: string }) {
  const { t, tCode, lang } = useI18n();
  const q = useQuery({ queryKey: ["admin", "subaccounts", customerId], queryFn: () => api<{ items: SubAccountRow[] }>(`/admin/customers/${customerId}/subaccounts`) });
  return (
    <Card className="mt-4"><CardHeader><CardTitle>{t("contacts.admin_title")}</CardTitle></CardHeader>
      <CardContent>
        {q.isLoading ? <Skeleton className="h-16" /> : (q.data?.items.length ?? 0) === 0 ? <p className="text-sm text-muted-foreground">{t("contacts.none")}</p> : (
          <ResponsiveTable rows={q.data!.items} rowKey={(x) => x.id} columns={[
            { header: t("billing.name"), cell: (x) => x.name, primary: true },
            { header: t("admin.users.email"), cell: (x) => x.email },
            { header: t("account.permissions"), cell: (x) => <div className="flex flex-wrap gap-1">{x.permissions.map((p) => <Badge key={p} variant="secondary">{tCode(`account.perm_${p}`)}</Badge>)}</div> },
            { header: t("admin.users.created"), cell: (x) => formatDate(x.created_at, lang) },
          ]} />
        )}
      </CardContent>
    </Card>
  );
}
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowClockwiseIcon, GlobeIcon, LifebuoyIcon } from "@phosphor-icons/react";
import { TaxExemptBadge, TaxExemptToggle } from "@/components/billing/TaxExemptToggle";
        <PageHeader title={displayName(c)} description={<span className="flex flex-wrap items-center gap-2"><span className="break-all">{c.email}</span><StatusBadge status={c.status} /><TaxExemptBadge exempt={c.tax_exempt} />{!manage && <Badge variant="secondary">{tCode("workspace.read_only")}</Badge>}</span>} actions={<div className="flex flex-wrap gap-2"><Button variant="outline" size="sm" disabled={q.isFetching} onClick={() => void refresh()}><ArrowClockwiseIcon className={q.isFetching ? "animate-spin" : ""} />{tCode("workspace.refresh")}</Button>{manage && <><ClientAccountActions customerId={c.id} closed={c.status === "closed"} /><CustomerKycDialog customerId={c.id} label={tCode("workspace.kyc")} /></>}{access.finance && access.manage_customer && <CreditDialog customerId={c.id} currency={c.currency} />}</div>} />
            <CardContent className="grid gap-3 text-sm">
              <div className="grid gap-1">
                {[c.organization, `${c.address_line1} ${c.address_line2}`.trim(), `${c.postal_code} ${c.city}`.trim(), `${c.region} ${c.country}`.trim(), c.phone, c.tax_id].filter((x) => x && x.trim()).map((x, i) => <div key={i}>{x}</div>)}
                {c.vat_number ? <div><span className="text-muted-foreground">{t("billing.vat_number")}: </span><span className="font-mono text-xs">{c.vat_number}</span></div> : null}
                <div className="text-muted-foreground">{t("admin.users.created")}: {formatDate(c.created_at, lang)}</div>
              {manage ? <TaxExemptToggle customerId={c.id} exempt={!!c.tax_exempt} /> : (
                <div className="flex items-center gap-2">
                  <span className="text-muted-foreground">{t("billing.tax_exempt")}</span>
                  {c.tax_exempt ? <TaxExemptBadge exempt /> : <span>{t("content.no")}</span>}
                </div>
              )}
            { header: t("client.note"), cell: (x) => x.note || x.kind },
            <Card key={n.id}><CardContent className="pt-6 text-sm"><p className="whitespace-pre-wrap">{n.body}</p><p className="mt-2 text-xs text-muted-foreground">{n.author ?? "-"} · {formatDateTime(n.created_at, lang)}</p></CardContent></Card>
import { ArrowClockwiseIcon, GlobeIcon, LifebuoyIcon, UserSwitchIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { ConfirmAction } from "@/components/ConfirmAction";
import { api, ApiError, setCsrfToken } from "@/lib/api";
        <PageHeader title={displayName(c)} description={<span className="flex flex-wrap items-center gap-2"><span className="break-all">{c.email}</span><StatusBadge status={c.status} />{!manage && <Badge variant="secondary">{tCode("workspace.read_only")}</Badge>}</span>} actions={<div className="flex flex-wrap gap-2"><Button variant="outline" size="sm" disabled={q.isFetching} onClick={() => void refresh()}><ArrowClockwiseIcon className={q.isFetching ? "animate-spin" : ""} />{tCode("workspace.refresh")}</Button>{manage && <><ClientAccountActions customerId={c.id} closed={c.status === "closed"} /><CustomerKycDialog customerId={c.id} label={tCode("workspace.kyc")} /></>}{access.finance && access.manage_customer && <CreditDialog customerId={c.id} currency={c.currency} />}</div>} />
interface SubAccountRow { id: string; user_id: string; email: string; name: string; permissions: string[]; created_at: string }
  const loginAsUser = async (userId: string) => {
    try {
      const r = await api<{ csrf_token: string; redirect: string }>(`/admin/users/${userId}/login-as`, { method: "POST" });
      setCsrfToken(r.csrf_token);
      window.location.assign(r.redirect);
    } catch (e) {
      toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
    }
  };
            { header: t("client_actions.login_as"), cell: (x) => (
              <ConfirmAction destructive={false} description={t("client_actions.login_as_user_hint", { email: x.email })} confirmLabel={t("client_actions.login_as")} onConfirm={() => void loginAsUser(x.user_id)}>
                <Button size="sm" variant="outline" data-testid={`login-as-user-${x.user_id}`}><UserSwitchIcon />{t("client_actions.login_as")}</Button>
              </ConfirmAction>
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { api, ApiError } from "@/lib/api";
          {manage && <OverdueReminderOptOutCard customerId={c.id} optedOut={!!c.overdue_reminders_opt_out} />}
function OverdueReminderOptOutCard({ customerId, optedOut }: { customerId: string; optedOut: boolean }) {
  const { t, tCode } = useI18n();
  const m = useMutation({
    mutationFn: (next: boolean) => api(`/admin/customers/${customerId}`, { method: "PATCH", body: { overdue_reminders_opt_out: next } }),
    onSuccess: () => { toast.success(t("common.saved")); void qc.invalidateQueries({ queryKey: workspaceKey(customerId) }); void qc.invalidateQueries({ queryKey: ["admin", "customers"] }); },
    onError: (e) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
    <Card data-testid="overdue-reminders-opt-out">
      <CardHeader>
        <CardTitle>{t("admin.overdue.opt_out")}</CardTitle>
        <CardDescription>{t("admin.overdue.opt_out_hint")}</CardDescription>
      </CardHeader>
        <div className="flex items-start justify-between gap-4">
          <Label htmlFor="od-opt-out">{optedOut ? t("admin.overdue.enable_reminders") : t("admin.overdue.opt_out")}</Label>
          <Switch id="od-opt-out" checked={optedOut} disabled={m.isPending} onCheckedChange={(v) => m.mutate(v)} />
              <div className="pt-2"><AdminMarketingPref customerId={c.id} optOut={!!c.marketing_opt_out} manage={manage} /></div>
/** Staff view / toggle of marketing email consent (WHMCS General → Marketing Emails Opt-Out). */
function AdminMarketingPref({ customerId, optOut, manage }: { customerId: string; optOut: boolean; manage: boolean }) {
  const set = useMutation({
    mutationFn: (marketing_opt_out: boolean) => api(`/admin/customers/${customerId}`, { method: "PATCH", body: { marketing_opt_out } }),
    onSuccess: () => { toast.success(t("common.saved")); void qc.invalidateQueries({ queryKey: workspaceKey(customerId) }); },
    <div className="flex items-start justify-between gap-3 rounded-md border p-3" data-testid="admin-marketing-pref">
      <div className="grid gap-0.5">
        <Label htmlFor={`mkt-${customerId}`}>{t("campaign.admin_pref_label")}</Label>
        <p className="text-xs text-muted-foreground">{optOut ? t("campaign.admin_pref_opted_out") : t("campaign.admin_pref_opted_in")}</p>
      <Switch
        id={`mkt-${customerId}`}
        checked={!optOut}
        disabled={!manage || set.isPending}
        onCheckedChange={(on) => set.mutate(!on)}
      />
import { useEffect, useState } from "react";
import { SelectField } from "@/components/SelectField";
          <PreferredLanguageCard key={`${c.owner_user_id ?? "none"}:${c.locale ?? ""}`} customerId={c.id} locale={c.locale ?? null} hasLogin={!!c.owner_user_id} manage={manage} />
/** Preferred language for mail/PDF/client area (owner user.locale). */
function PreferredLanguageCard({ customerId, locale, hasLogin, manage }: { customerId: string; locale: string | null; hasLogin: boolean; manage: boolean }) {
  const { t, tCode, languages } = useI18n();
  const current = locale && languages.some((l) => l.code === locale) ? locale : (languages[0]?.code ?? "en");
  const [value, setValue] = useState(current);
  const save = useMutation({
    mutationFn: (next: string) => api(`/admin/customers/${customerId}`, { method: "PATCH", body: { locale: next } }),
    onSuccess: () => {
      toast.success(t("common.saved"));
      void qc.invalidateQueries({ queryKey: workspaceKey(customerId) });
    },
  const label = languages.find((l) => l.code === (locale ?? current))?.name ?? locale ?? t("clients.default");
    <Card data-testid="preferred-language">
        <CardTitle>{t("clients.language")}</CardTitle>
        <CardDescription>{t("clients.language_hint")}</CardDescription>
        {!hasLogin ? (
          <p className="text-sm text-muted-foreground">{t("clients.language_none")}</p>
        ) : manage && languages.length > 0 ? (
          <div className="flex flex-col gap-3 sm:flex-row sm:items-end">
            <div className="min-w-0 flex-1">
              <SelectField id="cust-lang" label={t("clients.language")} value={value} onChange={setValue} options={languages.map((l) => ({ value: l.code, label: l.name }))} />
            </div>
            <Button type="button" disabled={save.isPending || value === (locale ?? current)} onClick={() => save.mutate(value)}>{t("common.save")}</Button>
          </div>
        ) : (
          <p className="text-sm" data-testid="preferred-language-value">{label}</p>
import { ArrowClockwiseIcon, GlobeIcon, LifebuoyIcon, NotePencilIcon } from "@phosphor-icons/react";
import { Field, FormError } from "@/components/Field";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
          <Card><CardHeader className="flex flex-row items-start justify-between gap-2 space-y-0"><CardTitle>{t("client.tab.profile")}</CardTitle>{manage && <AdminTaxIdsEdit customerId={c.id} taxId={c.tax_id} vatNumber={c.vat_number ?? ""} country={c.country} />}</CardHeader>
              {[c.organization, `${c.address_line1} ${c.address_line2}`.trim(), `${c.postal_code} ${c.city}`.trim(), `${c.region} ${c.country}`.trim(), c.phone].filter((x) => x && x.trim()).map((x, i) => <div key={i}>{x}</div>)}
              {c.tax_id?.trim() ? <div data-testid="profile-tax-id">{t("profile.tax_id")}: <span className="font-mono">{c.tax_id}</span></div> : null}
              {c.vat_number?.trim() ? <div data-testid="profile-vat-number">{t("profile.vat")}: <span className="font-mono">{c.vat_number}</span></div> : null}
/** Staff edit of tax ID / EU VAT (WHMCS client Tax ID), frozen onto invoices at finalize. */
function AdminTaxIdsEdit({ customerId, taxId, vatNumber, country }: { customerId: string; taxId: string; vatNumber: string; country: string }) {
  const [open, setOpen] = useState(false);
  const [tax, setTax] = useState(taxId);
  const [vat, setVat] = useState(vatNumber);
  const [error, setError] = useState<string | null>(null);
    mutationFn: () => api(`/admin/customers/${customerId}`, {
      method: "PATCH",
      body: { tax_id: tax.trim(), vat_number: vat.trim(), ...(country ? { country } : {}) },
    }),
      setOpen(false); setError(null); toast.success(t("common.saved"));
      void qc.invalidateQueries({ queryKey: ["admin", "customers"] });
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
    <>
      <Button size="sm" variant="outline" data-testid="admin-tax-ids-edit" onClick={() => { setTax(taxId); setVat(vatNumber); setError(null); setOpen(true); }}>
        <NotePencilIcon aria-hidden />{t("profile.tax_edit")}
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t("profile.tax_edit")}</DialogTitle>
            <DialogDescription>{t("profile.tax_edit_help")}</DialogDescription>
          </DialogHeader>
          <form id={`edit-tax-${customerId}`} className="grid gap-3" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
            <FormError message={error} />
            <Field id={`at-tax-${customerId}`} label={t("profile.tax_id")} hint={t("profile.tax_id_hint")} maxLength={40} value={tax} onChange={(e) => setTax(e.target.value)} />
            <Field id={`at-vat-${customerId}`} label={t("profile.vat")} hint={t("profile.vat_hint")} maxLength={40} spellCheck={false} value={vat} onChange={(e) => setVat(e.target.value)} />
          </form>
          <DialogFooter>
            <Button type="submit" form={`edit-tax-${customerId}`} disabled={save.isPending}>{t("common.save")}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
import { notePinBody, notePinPath, sortNotesByPin } from "@/lib/admin/clientNotes";
  const refresh = () =>
    Promise.all([
      qc.invalidateQueries({ queryKey: workspaceKey(id) }),
      qc.invalidateQueries({ queryKey: activityKey(id) }),
      qc.invalidateQueries({ queryKey: ["admin", "notes", id] }),
    ]);
  const notesSorted = sortNotesByPin(d.notes);
  const pinnedNotes = notesSorted.filter((n) => n.sticky);
              {pinnedNotes.length === 0 ? <span className="text-muted-foreground">-</span> : pinnedNotes.map((n) => <p key={n.id} className="whitespace-pre-wrap rounded-md border p-2">{n.body}</p>)}
          {notesSorted.length === 0 ? <p className="text-sm text-muted-foreground">-</p> : notesSorted.map((n) => (
            { header: t("billing.number"), cell: (x) => x.invoice_id ? <Link className="hover:underline font-mono text-xs" to={`/admin/invoices/${x.invoice_id}`}>{x.invoice_id.slice(0, 8)}</Link> : "-" },
