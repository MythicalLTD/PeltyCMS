import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useParams } from "react-router";
import { CheckCircleIcon, PlusIcon, PulseIcon, TrashIcon, WarningIcon, WrenchIcon } from "@phosphor-icons/react";
import { PageHeader } from "@/components/PageHeader";
import { EmptyState } from "@/components/EmptyState";
import { FormError } from "@/components/Field";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle, AlertDialogTrigger } from "@/components/ui/alert-dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { api, ApiError } from "@/lib/api";
import { useMe } from "@/lib/auth";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

export const KINDS = ["outage", "degraded", "maintenance"] as const;
export const PRIORITIES = ["low", "medium", "high", "critical"] as const;
export const STATUSES = ["scheduled", "investigating", "identified", "monitoring", "resolved"] as const;
export type AdminFilter = "all" | "open" | "scheduled" | "resolved";
export interface IssueUpdate { id: string; status: string; message: string; created_at: string }
export interface NetworkIssue {
  id: string;
  title: string;
  description: string;
  component: string;
  kind: string;
  priority: string;
  status: string;
  starts_at: string;
  ends_at: string | null;
  created_at: string;
  updated_at: string;
  updates: IssueUpdate[];
  server_id?: string | null;
  product_id?: string | null;
  server_name?: string | null;
  product_name?: string | null;
  affects_me?: boolean;
}

/** Split issues for display: active (not resolved, not future-scheduled), scheduled, resolved. */
export function groupIssues(items: NetworkIssue[], now = Date.now()) {
  const active = items.filter((i) => i.status !== "resolved" && !(i.status === "scheduled" && Date.parse(i.starts_at) > now));
  const scheduled = items.filter((i) => i.status === "scheduled" && Date.parse(i.starts_at) > now);
  const resolved = items.filter((i) => i.status === "resolved");
  return { active, scheduled, resolved };
}

/** Admin list filter: open = not resolved (includes in-progress scheduled). */
export function filterAdminIssues(items: NetworkIssue[], filter: AdminFilter, now = Date.now()) {
  if (filter === "all") return items;
  if (filter === "resolved") return items.filter((i) => i.status === "resolved");
  if (filter === "scheduled") return items.filter((i) => i.status === "scheduled" && Date.parse(i.starts_at) > now);
  return items.filter((i) => i.status !== "resolved");
}

const SEVERITY: Record<string, number> = { outage: 3, degraded: 2, maintenance: 1 };

/** Unique named components with the worst open kind (or operational). */
export function componentHealth(items: NetworkIssue[], now = Date.now()) {
  const g = groupIssues(items, now);
  const open = [...g.active, ...g.scheduled];
  const names = [...new Set(open.map((i) => i.component.trim()).filter(Boolean))].sort((a, b) => a.localeCompare(b));
  return names.map((name) => {
    const related = open.filter((i) => i.component.trim() === name);
    const worst = related.reduce((a, b) => ((SEVERITY[b.kind] ?? 0) > (SEVERITY[a.kind] ?? 0) ? b : a), related[0]!);
    return { name, kind: worst.kind, status: worst.status };
  });
}

function IssueCard({ i, actions }: { i: NetworkIssue; actions?: React.ReactNode }) {
  const { t, tCode, lang } = useI18n();
  const Icon = i.kind === "maintenance" ? WrenchIcon : i.status === "resolved" ? CheckCircleIcon : WarningIcon;
  return (
    <Card className={i.affects_me ? "border-destructive/60" : undefined}>
      <CardHeader>
        <CardTitle className="flex flex-wrap items-center gap-2"><Icon aria-hidden className="size-5 text-muted-foreground" />{i.title}</CardTitle>
        <CardDescription className="flex flex-wrap items-center gap-2">
          <Badge variant={i.status === "resolved" ? "secondary" : "outline"}>{tCode(`netstatus.status.${i.status}`)}</Badge>
          <Badge variant="outline">{tCode(`netstatus.kind.${i.kind}`)}</Badge>
          <Badge variant={i.priority === "critical" || i.priority === "high" ? "destructive" : "outline"}>{tCode(`netstatus.priority.${i.priority}`)}</Badge>
          {i.affects_me && <Badge variant="destructive">{t("netstatus.affects_you")}</Badge>}
          {i.component && <span>{i.component}</span>}
          {i.server_name && <span>{t("netstatus.server")}: {i.server_name}</span>}
          {i.product_name && <span>{t("netstatus.product")}: {i.product_name}</span>}
          <span>{formatDateTime(i.starts_at, lang)}{i.ends_at ? `, ${formatDateTime(i.ends_at, lang)}` : ""}</span>
        </CardDescription>
        {actions && <CardAction>{actions}</CardAction>}
      </CardHeader>
      {(i.description || i.updates.length > 0) && (
        <CardContent className="grid gap-3 text-sm">
          {i.description && <p className="whitespace-pre-wrap">{i.description}</p>}
          {i.updates.length > 0 && (
            <ol className="grid gap-2 border-l pl-4">
              {i.updates.map((u) => (
                <li key={u.id} className="grid gap-0.5">
                  <span className="text-xs text-muted-foreground">{tCode(`netstatus.status.${u.status}`)} · {formatDateTime(u.created_at, lang)}</span>
                  <span className="whitespace-pre-wrap">{u.message}</span>
                </li>
              ))}
            </ol>
          )}
        </CardContent>
      )}
    </Card>
  );
}

function SubscribeCard() {
  const { t, tCode, lang } = useI18n();
  const [email, setEmail] = useState("");
  const [website, setWebsite] = useState("");
  const [error, setError] = useState<string | null>(null);
  const sub = useMutation({
    mutationFn: () => api<{ ok: boolean }>("/public/network-status/subscribe", { method: "POST", body: { email, locale: lang, website } }),
    onSuccess: () => { setError(null); setEmail(""); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("netstatus.subscribe_title")}</CardTitle>
        <CardDescription>{t("netstatus.subscribe_hint")}</CardDescription>
      </CardHeader>
      <CardContent>
        {sub.isSuccess ? <p className="text-sm text-muted-foreground">{t("netstatus.subscribe_ok")}</p> : (
          <form className="grid gap-3 sm:grid-cols-[1fr_auto] sm:items-end" onSubmit={(e) => { e.preventDefault(); sub.mutate(); }}>
            <FormError message={error} />
            <div className="grid gap-2 sm:col-span-2">
              <Label htmlFor="ns-email">{t("netstatus.subscribe_email")}</Label>
              <Input id="ns-email" type="email" required maxLength={254} autoComplete="email" value={email} onChange={(e) => setEmail(e.target.value)} />
            </div>
            {/* Honeypot: leave empty */}
            <input tabIndex={-1} autoComplete="off" aria-hidden className="hidden" value={website} onChange={(e) => setWebsite(e.target.value)} />
            <Button type="submit" disabled={sub.isPending} className="sm:col-start-2">{t("netstatus.subscribe")}</Button>
          </form>
        )}
      </CardContent>
    </Card>
  );
}

export function NetworkStatusPage() {
  const { t, tCode } = useI18n();
  const me = useMe();
  const { data, isLoading } = useQuery({
    queryKey: ["netstatus", me.data?.id ?? "anon"],
    queryFn: () => api<{ operational: boolean; items: NetworkIssue[] }>("/public/network-status"),
    refetchInterval: 60_000,
  });
  const g = groupIssues(data?.items ?? []);
  const components = componentHealth(data?.items ?? []);
  const empty = !isLoading && !!data && g.active.length === 0 && g.scheduled.length === 0 && g.resolved.length === 0;
  return (
    <div className="flex w-full flex-col gap-6">
      <PageHeader title={t("netstatus.title")} description={t("netstatus.subtitle")} />
      {isLoading ? <Skeleton className="h-16 w-full" /> : (
        <Alert variant={data?.operational ? "default" : "destructive"}>
          {data?.operational ? <CheckCircleIcon aria-hidden /> : <WarningIcon aria-hidden />}
          <AlertTitle>{data?.operational ? t("netstatus.all_ok") : t("netstatus.has_issues")}</AlertTitle>
          <AlertDescription>{t("netstatus.auto_refresh")}</AlertDescription>
        </Alert>
      )}
      {empty && <EmptyState icon={PulseIcon} title={t("netstatus.none")} />}
      {components.length > 0 && (
        <section className="grid gap-2">
          <h2 className="text-lg font-semibold">{t("netstatus.components")}</h2>
          <ul className="grid gap-2 sm:grid-cols-2">
            {components.map((c) => (
              <li key={c.name} className="flex flex-wrap items-center gap-2 text-sm">
                <span className="font-medium">{c.name}</span>
                <Badge variant="outline">{tCode(`netstatus.kind.${c.kind}`)}</Badge>
                <Badge variant={c.status === "resolved" ? "secondary" : "outline"}>{tCode(`netstatus.status.${c.status}`)}</Badge>
              </li>
            ))}
          </ul>
        </section>
      )}
      {g.active.map((i) => <IssueCard key={i.id} i={i} />)}
      {g.scheduled.length > 0 && <h2 className="text-lg font-semibold">{t("netstatus.scheduled")}</h2>}
      {g.scheduled.map((i) => <IssueCard key={i.id} i={i} />)}
      {g.resolved.length > 0 && <h2 className="text-lg font-semibold">{t("netstatus.recent")}</h2>}
      {g.resolved.map((i) => <IssueCard key={i.id} i={i} />)}
      <SubscribeCard />
    </div>
  );
}

/** Public confirm page (POST on click, like campaign unsubscribe). */
export function StatusConfirmPage() {
  const { t } = useI18n();
  const { token = "" } = useParams();
  const look = useQuery({ queryKey: ["netstatus", "confirm", token], queryFn: () => api<{ email: string; confirmed: boolean }>(`/public/network-status/confirm/${token}`), retry: false });
  const go = useMutation({ mutationFn: () => api(`/public/network-status/confirm/${token}`, { method: "POST" }) });
  return (
    <Card className="w-full max-w-md">
      <CardHeader>
        <CardTitle>{t("netstatus.confirm_title")}</CardTitle>
        {look.data && <CardDescription>{t("netstatus.confirm_hint", { email: look.data.email })}</CardDescription>}
      </CardHeader>
      <CardContent className="grid gap-3">
        {look.isError && <p className="text-sm text-destructive">{t("netstatus.confirm_invalid")}</p>}
        {(go.isSuccess || look.data?.confirmed) ? <p className="text-sm">{t("netstatus.confirm_done")}</p> : look.data && !look.data.confirmed && (
          <Button disabled={go.isPending} onClick={() => go.mutate()}>{t("netstatus.confirm")}</Button>
        )}
      </CardContent>
    </Card>
  );
}

/** Public unsubscribe page for status subscribers. */
export function StatusUnsubscribePage() {
  const { t } = useI18n();
  const { token = "" } = useParams();
  const look = useQuery({ queryKey: ["netstatus", "unsub", token], queryFn: () => api<{ email: string }>(`/public/network-status/unsubscribe/${token}`), retry: false });
  const go = useMutation({ mutationFn: () => api(`/public/network-status/unsubscribe/${token}`, { method: "POST" }) });
  return (
    <Card className="w-full max-w-md">
      <CardHeader>
        <CardTitle>{t("netstatus.unsub_title")}</CardTitle>
        {look.data && <CardDescription>{t("netstatus.unsub_hint", { email: look.data.email })}</CardDescription>}
      </CardHeader>
      <CardContent className="grid gap-3">
        {look.isError && <p className="text-sm text-destructive">{t("netstatus.unsub_invalid")}</p>}
        {go.isSuccess ? <p className="text-sm">{t("netstatus.unsub_done")}</p> : look.data && (
          <Button disabled={go.isPending} onClick={() => go.mutate()}>{t("netstatus.unsub_confirm")}</Button>
        )}
      </CardContent>
    </Card>
  );
}

const toLocalInput = (iso: string | null) => (iso ? new Date(new Date(iso).getTime() - new Date().getTimezoneOffset() * 60000).toISOString().slice(0, 16) : "");
const fromLocalInput = (v: string) => (v ? new Date(v).toISOString() : null);
const NONE = "__none__";

function EnumSelect({ id, value, onChange, values, prefix }: { id: string; value: string; onChange: (v: string) => void; values: readonly string[]; prefix: string }) {
  const { tCode } = useI18n();
  return (
    <Select value={value} onValueChange={onChange}>
      <SelectTrigger id={id} className="w-full"><SelectValue /></SelectTrigger>
      <SelectContent>{values.map((v) => <SelectItem key={v} value={v}>{tCode(`${prefix}.${v}`)}</SelectItem>)}</SelectContent>
    </Select>
  );
}

function IssueDialog({ issue, onDone }: { issue?: NetworkIssue; onDone: () => void }) {
  const { t, tCode } = useI18n();
  const [open, setOpen] = useState(false);
  const init = () => ({
    title: issue?.title ?? "",
    description: issue?.description ?? "",
    component: issue?.component ?? "",
    kind: issue?.kind ?? "outage",
    priority: issue?.priority ?? "medium",
    status: issue?.status ?? "investigating",
    starts_at: toLocalInput(issue?.starts_at ?? null),
    ends_at: toLocalInput(issue?.ends_at ?? null),
    server_id: issue?.server_id ?? "",
    product_id: issue?.product_id ?? "",
  });
  const [f, setF] = useState(init);
  const [error, setError] = useState<string | null>(null);
  const servers = useQuery({
    queryKey: ["admin", "servers"],
    queryFn: () => api<{ items: { id: string; name: string }[] }>("/admin/servers"),
    enabled: open,
  });
  const products = useQuery({
    queryKey: ["admin", "products", "all"],
    queryFn: () => api<{ items: { id: string; name: string }[] }>("/admin/catalog/products"),
    enabled: open,
  });
  const save = useMutation({
    mutationFn: () => api(issue ? `/admin/network-issues/${issue.id}` : "/admin/network-issues", {
      method: issue ? "PUT" : "POST",
      body: {
        ...f,
        starts_at: fromLocalInput(f.starts_at),
        ends_at: fromLocalInput(f.ends_at),
        server_id: f.server_id || null,
        product_id: f.product_id || null,
      },
    }),
    onSuccess: () => { setOpen(false); setError(null); onDone(); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (o) setF(init()); }}>
      <DialogTrigger asChild>{issue ? <Button size="sm" variant="outline">{t("common.edit")}</Button> : <Button size="sm"><PlusIcon aria-hidden />{t("netstatus.new")}</Button>}</DialogTrigger>
      <DialogContent className="max-h-[90dvh] overflow-y-auto">
        <DialogHeader><DialogTitle>{issue ? t("common.edit") : t("netstatus.new")}</DialogTitle></DialogHeader>
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); save.mutate(); }}>
          <FormError message={error} />
          <div className="grid gap-2"><Label htmlFor="ni-title">{t("netstatus.issue_title")}</Label><Input id="ni-title" required maxLength={200} value={f.title} onChange={(e) => setF({ ...f, title: e.target.value })} /></div>
          <div className="grid gap-2"><Label htmlFor="ni-comp">{t("netstatus.component")}</Label><Input id="ni-comp" maxLength={120} value={f.component} onChange={(e) => setF({ ...f, component: e.target.value })} /></div>
          <div className="grid gap-4 *:min-w-0 sm:grid-cols-3">
            <div className="grid gap-2"><Label htmlFor="ni-kind">{t("netstatus.kind")}</Label><EnumSelect id="ni-kind" value={f.kind} onChange={(v) => setF({ ...f, kind: v })} values={KINDS} prefix="netstatus.kind" /></div>
            <div className="grid gap-2"><Label htmlFor="ni-prio">{t("netstatus.priority")}</Label><EnumSelect id="ni-prio" value={f.priority} onChange={(v) => setF({ ...f, priority: v })} values={PRIORITIES} prefix="netstatus.priority" /></div>
            <div className="grid gap-2"><Label htmlFor="ni-status">{t("netstatus.status")}</Label><EnumSelect id="ni-status" value={f.status} onChange={(v) => setF({ ...f, status: v })} values={STATUSES} prefix="netstatus.status" /></div>
          </div>
          <div className="grid gap-4 *:min-w-0 sm:grid-cols-2">
            <div className="grid gap-2">
              <Label htmlFor="ni-server">{t("netstatus.server")}</Label>
              <Select value={f.server_id || NONE} onValueChange={(v) => setF({ ...f, server_id: v === NONE ? "" : v })}>
                <SelectTrigger id="ni-server" className="w-full"><SelectValue placeholder={t("netstatus.link_none")} /></SelectTrigger>
                <SelectContent>
                  <SelectItem value={NONE}>{t("netstatus.link_none")}</SelectItem>
                  {(servers.data?.items ?? []).map((s) => <SelectItem key={s.id} value={s.id}>{s.name}</SelectItem>)}
                </SelectContent>
              </Select>
            </div>
            <div className="grid gap-2">
              <Label htmlFor="ni-product">{t("netstatus.product")}</Label>
              <Select value={f.product_id || NONE} onValueChange={(v) => setF({ ...f, product_id: v === NONE ? "" : v })}>
                <SelectTrigger id="ni-product" className="w-full"><SelectValue placeholder={t("netstatus.link_none")} /></SelectTrigger>
                <SelectContent>
                  <SelectItem value={NONE}>{t("netstatus.link_none")}</SelectItem>
                  {(products.data?.items ?? []).map((p) => <SelectItem key={p.id} value={p.id}>{p.name}</SelectItem>)}
                </SelectContent>
              </Select>
            </div>
          </div>
          <div className="grid gap-4 *:min-w-0 sm:grid-cols-2">
            <div className="grid gap-2"><Label htmlFor="ni-start">{t("netstatus.starts_at")}</Label><Input id="ni-start" type="datetime-local" value={f.starts_at} onChange={(e) => setF({ ...f, starts_at: e.target.value })} /></div>
            <div className="grid gap-2"><Label htmlFor="ni-end">{t("netstatus.ends_at")}</Label><Input id="ni-end" type="datetime-local" value={f.ends_at} onChange={(e) => setF({ ...f, ends_at: e.target.value })} /></div>
          </div>
          <div className="grid gap-2"><Label htmlFor="ni-desc">{t("billing.description")}</Label><Textarea id="ni-desc" rows={4} value={f.description} onChange={(e) => setF({ ...f, description: e.target.value })} /></div>
          <DialogFooter><Button type="submit" disabled={save.isPending}>{t("common.save")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function PostUpdateDialog({ issue, onDone }: { issue: NetworkIssue; onDone: () => void }) {
  const { t, tCode } = useI18n();
  const [open, setOpen] = useState(false);
  const [status, setStatus] = useState(issue.status);
  const [message, setMessage] = useState("");
  const [error, setError] = useState<string | null>(null);
  const post = useMutation({
    mutationFn: () => api(`/admin/network-issues/${issue.id}/updates`, { method: "POST", body: { status, message } }),
    onSuccess: () => { setOpen(false); setMessage(""); setError(null); onDone(); },
    onError: (e) => setError(e instanceof ApiError ? tCode(e.code) : t("error.internal")),
  });
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild><Button size="sm" variant="outline">{t("netstatus.post_update")}</Button></DialogTrigger>
      <DialogContent>
        <DialogHeader><DialogTitle>{t("netstatus.post_update")}</DialogTitle></DialogHeader>
        <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); post.mutate(); }}>
          <FormError message={error} />
          <div className="grid gap-2"><Label htmlFor="nu-status">{t("netstatus.status")}</Label><EnumSelect id="nu-status" value={status} onChange={setStatus} values={STATUSES} prefix="netstatus.status" /></div>
          <div className="grid gap-2"><Label htmlFor="nu-msg">{t("netstatus.message")}</Label><Textarea id="nu-msg" required rows={4} maxLength={5000} value={message} onChange={(e) => setMessage(e.target.value)} /></div>
          <DialogFooter><Button type="submit" disabled={post.isPending}>{t("netstatus.post_update")}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function AdminNetworkStatusPage() {
  const { t } = useI18n();
  const qc = useQueryClient();
  const [filter, setFilter] = useState<AdminFilter>("open");
  const { data, isLoading } = useQuery({
    queryKey: ["admin", "netstatus"],
    queryFn: () => api<{ items: NetworkIssue[]; subscribers: number }>("/admin/network-issues"),
  });
  const items = useMemo(() => filterAdminIssues(data?.items ?? [], filter), [data?.items, filter]);
  const done = () => { void qc.invalidateQueries({ queryKey: ["admin", "netstatus"] }); void qc.invalidateQueries({ queryKey: ["netstatus"] }); };
  const del = useMutation({ mutationFn: (id: string) => api(`/admin/network-issues/${id}`, { method: "DELETE" }), onSuccess: done });
  const filters: AdminFilter[] = ["all", "open", "scheduled", "resolved"];
  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title={t("netstatus.title")}
        description={data ? `${t("netstatus.admin_subtitle")} · ${t("netstatus.subscribers", { count: data.subscribers })}` : t("netstatus.admin_subtitle")}
        actions={<IssueDialog onDone={done} />}
      />
      <div className="flex flex-wrap gap-2">
        {filters.map((f) => (
          <Button key={f} size="sm" variant={filter === f ? "default" : "outline"} onClick={() => setFilter(f)}>
            {t(`netstatus.filter_${f}`)}
          </Button>
        ))}
      </div>
      {isLoading && <Skeleton className="h-24 w-full" />}
      {data && items.length === 0 && <EmptyState icon={PulseIcon} title={t("netstatus.none")} />}
      {items.map((i) => (
        <IssueCard key={i.id} i={i} actions={
          <div className="flex flex-wrap justify-end gap-2">
            <PostUpdateDialog issue={i} onDone={done} />
            <IssueDialog issue={i} onDone={done} />
            <AlertDialog>
              <AlertDialogTrigger asChild><Button size="icon" variant="ghost" aria-label={t("common.delete")}><TrashIcon aria-hidden /></Button></AlertDialogTrigger>
              <AlertDialogContent>
                <AlertDialogHeader><AlertDialogTitle>{t("netstatus.delete_confirm")}</AlertDialogTitle></AlertDialogHeader>
                <AlertDialogFooter><AlertDialogCancel>{t("action.cancel")}</AlertDialogCancel><AlertDialogAction onClick={() => del.mutate(i.id)}>{t("common.delete")}</AlertDialogAction></AlertDialogFooter>
              </AlertDialogContent>
            </AlertDialog>
          </div>
        } />
      ))}
    </div>
  );
}
import { useState } from "react";
import { useParams } from "react-router";
export interface NetworkIssue { id: string; title: string; description: string; component: string; kind: string; priority: string; status: string; starts_at: string; ends_at: string | null; created_at: string; updated_at: string; updates: IssueUpdate[] }
const SEVERITY: Record<string, number> = { outage: 3, degraded: 2, maintenance: 1 };
/** Unique named components with the worst open kind (or operational). */
export function componentHealth(items: NetworkIssue[], now = Date.now()) {
  const g = groupIssues(items, now);
  const open = [...g.active, ...g.scheduled];
  const names = [...new Set(open.map((i) => i.component.trim()).filter(Boolean))].sort((a, b) => a.localeCompare(b));
  return names.map((name) => {
    const related = open.filter((i) => i.component.trim() === name);
    const worst = related.reduce((a, b) => ((SEVERITY[b.kind] ?? 0) > (SEVERITY[a.kind] ?? 0) ? b : a), related[0]!);
    return { name, kind: worst.kind, status: worst.status };
  const { tCode, lang } = useI18n();
    <Card>
function SubscribeCard() {
  const [email, setEmail] = useState("");
  const [website, setWebsite] = useState("");
  const sub = useMutation({
    mutationFn: () => api<{ ok: boolean }>("/public/network-status/subscribe", { method: "POST", body: { email, locale: lang, website } }),
    onSuccess: () => { setError(null); setEmail(""); },
    <Card>
        <CardTitle>{t("netstatus.subscribe_title")}</CardTitle>
        <CardDescription>{t("netstatus.subscribe_hint")}</CardDescription>
      <CardContent>
        {sub.isSuccess ? <p className="text-sm text-muted-foreground">{t("netstatus.subscribe_ok")}</p> : (
          <form className="grid gap-3 sm:grid-cols-[1fr_auto] sm:items-end" onSubmit={(e) => { e.preventDefault(); sub.mutate(); }}>
            <FormError message={error} />
            <div className="grid gap-2 sm:col-span-2">
              <Label htmlFor="ns-email">{t("netstatus.subscribe_email")}</Label>
              <Input id="ns-email" type="email" required maxLength={254} autoComplete="email" value={email} onChange={(e) => setEmail(e.target.value)} />
            {/* Honeypot: leave empty */}
            <input tabIndex={-1} autoComplete="off" aria-hidden className="hidden" value={website} onChange={(e) => setWebsite(e.target.value)} />
            <Button type="submit" disabled={sub.isPending} className="sm:col-start-2">{t("netstatus.subscribe")}</Button>
          </form>
        )}
      </CardContent>
  const { data, isLoading } = useQuery({ queryKey: ["netstatus"], queryFn: () => api<{ operational: boolean; items: NetworkIssue[] }>("/public/network-status"), refetchInterval: 60_000 });
  const components = componentHealth(data?.items ?? []);
      {components.length > 0 && (
        <section className="grid gap-2">
          <h2 className="text-lg font-semibold">{t("netstatus.components")}</h2>
          <ul className="grid gap-2 sm:grid-cols-2">
            {components.map((c) => (
              <li key={c.name} className="flex flex-wrap items-center gap-2 text-sm">
                <span className="font-medium">{c.name}</span>
                <Badge variant="outline">{tCode(`netstatus.kind.${c.kind}`)}</Badge>
                <Badge variant={c.status === "resolved" ? "secondary" : "outline"}>{tCode(`netstatus.status.${c.status}`)}</Badge>
              </li>
            ))}
          </ul>
        </section>
      <SubscribeCard />
/** Public confirm page (POST on click, like campaign unsubscribe). */
export function StatusConfirmPage() {
  const { token = "" } = useParams();
  const look = useQuery({ queryKey: ["netstatus", "confirm", token], queryFn: () => api<{ email: string; confirmed: boolean }>(`/public/network-status/confirm/${token}`), retry: false });
  const go = useMutation({ mutationFn: () => api(`/public/network-status/confirm/${token}`, { method: "POST" }) });
    <Card className="w-full max-w-md">
        <CardTitle>{t("netstatus.confirm_title")}</CardTitle>
        {look.data && <CardDescription>{t("netstatus.confirm_hint", { email: look.data.email })}</CardDescription>}
      <CardContent className="grid gap-3">
        {look.isError && <p className="text-sm text-destructive">{t("netstatus.confirm_invalid")}</p>}
        {(go.isSuccess || look.data?.confirmed) ? <p className="text-sm">{t("netstatus.confirm_done")}</p> : look.data && !look.data.confirmed && (
          <Button disabled={go.isPending} onClick={() => go.mutate()}>{t("netstatus.confirm")}</Button>
        )}
      </CardContent>
/** Public unsubscribe page for status subscribers. */
export function StatusUnsubscribePage() {
  const { token = "" } = useParams();
  const look = useQuery({ queryKey: ["netstatus", "unsub", token], queryFn: () => api<{ email: string }>(`/public/network-status/unsubscribe/${token}`), retry: false });
  const go = useMutation({ mutationFn: () => api(`/public/network-status/unsubscribe/${token}`, { method: "POST" }) });
    <Card className="w-full max-w-md">
        <CardTitle>{t("netstatus.unsub_title")}</CardTitle>
        {look.data && <CardDescription>{t("netstatus.unsub_hint", { email: look.data.email })}</CardDescription>}
      <CardContent className="grid gap-3">
        {look.isError && <p className="text-sm text-destructive">{t("netstatus.unsub_invalid")}</p>}
        {go.isSuccess ? <p className="text-sm">{t("netstatus.unsub_done")}</p> : look.data && (
          <Button disabled={go.isPending} onClick={() => go.mutate()}>{t("netstatus.unsub_confirm")}</Button>
        )}
      </CardContent>
  const init = () => ({ title: issue?.title ?? "", description: issue?.description ?? "", component: issue?.component ?? "", kind: issue?.kind ?? "outage", priority: issue?.priority ?? "medium", status: issue?.status ?? "investigating", starts_at: toLocalInput(issue?.starts_at ?? null), ends_at: toLocalInput(issue?.ends_at ?? null) });
    mutationFn: () => api(issue ? `/admin/network-issues/${issue.id}` : "/admin/network-issues", { method: issue ? "PUT" : "POST", body: { ...f, starts_at: fromLocalInput(f.starts_at), ends_at: fromLocalInput(f.ends_at) } }),
  const { data, isLoading } = useQuery({ queryKey: ["admin", "netstatus"], queryFn: () => api<{ items: NetworkIssue[]; subscribers: number }>("/admin/network-issues") });
      <PageHeader
        title={t("netstatus.title")}
        description={data ? `${t("netstatus.admin_subtitle")} · ${t("netstatus.subscribers", { count: data.subscribers })}` : t("netstatus.admin_subtitle")}
        actions={<IssueDialog onDone={done} />}
      />
      {data && data.items.length === 0 && <EmptyState icon={PulseIcon} title={t("netstatus.none")} />}
      {data?.items.map((i) => (
import { Link, useParams } from "react-router";
  const names = [...new Set(open.map((i) => i.component.trim()).filter(Boolean))].toSorted((a, b) => a.localeCompare(b));
  const go = useMutation({
    mutationFn: () => api(`/public/network-status/confirm/${token}`, { method: "POST" }),
    onSuccess: () => setError(null),
  const done = go.isSuccess || !!look.data?.confirmed;
        {look.isLoading && <Skeleton className="h-10 w-full" />}
        <FormError message={error} />
        {done ? (
          <>
            <p className="text-sm">{t("netstatus.confirm_done")}</p>
            <Button asChild variant="outline"><Link to="/status">{t("netstatus.back_to_status")}</Link></Button>
          </>
        ) : look.data && !look.data.confirmed && (
  const go = useMutation({
    mutationFn: () => api(`/public/network-status/unsubscribe/${token}`, { method: "POST" }),
    onSuccess: () => setError(null),
        {look.isLoading && <Skeleton className="h-10 w-full" />}
        <FormError message={error} />
        {go.isSuccess ? (
          <>
            <p className="text-sm">{t("netstatus.unsub_done")}</p>
            <Button asChild variant="outline"><Link to="/status">{t("netstatus.back_to_status")}</Link></Button>
          </>
        ) : look.data && (
interface AdminSubscriber {
  email: string;
  locale: string;
  confirmed_at: string | null;
function AdminSubscribersCard() {
  const { t, lang } = useI18n();
    queryKey: ["admin", "netstatus", "subscribers"],
    queryFn: () => api<{ items: AdminSubscriber[]; confirmed: number; pending: number }>("/admin/network-status/subscribers"),
  const remove = useMutation({
    mutationFn: (id: string) => api(`/admin/network-status/subscribers/${id}`, { method: "DELETE" }),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: ["admin", "netstatus"] });
      void qc.invalidateQueries({ queryKey: ["admin", "netstatus", "subscribers"] });
    },
        <CardTitle>{t("netstatus.subscribers_title")}</CardTitle>
        <CardDescription>
          {data
            ? t("netstatus.subscribers_summary", { confirmed: data.confirmed, pending: data.pending })
            : t("netstatus.subscribers_hint")}
        {isLoading && <Skeleton className="h-16 w-full" />}
        {data && data.items.length === 0 && <p className="text-sm text-muted-foreground">{t("netstatus.subscribers_none")}</p>}
        {data && data.items.length > 0 && (
          <ul className="grid gap-2">
            {data.items.map((s) => (
              <li key={s.id} className="flex flex-wrap items-center justify-between gap-2 text-sm">
                <div className="grid gap-0.5">
                  <span className="font-medium">{s.email}</span>
                  <span className="text-xs text-muted-foreground">
                    {s.locale} · {s.confirmed_at ? t("netstatus.subscriber_confirmed") : t("netstatus.subscriber_pending")}
                    {" · "}
                    {formatDateTime(s.created_at, lang)}
                  </span>
                </div>
                <AlertDialog>
                  <AlertDialogTrigger asChild>
                    <Button size="icon" variant="ghost" aria-label={t("netstatus.subscriber_remove")} disabled={remove.isPending}>
                      <TrashIcon aria-hidden />
                    </Button>
                  </AlertDialogTrigger>
                  <AlertDialogContent>
                    <AlertDialogHeader>
                      <AlertDialogTitle>{t("netstatus.subscriber_remove_confirm", { email: s.email })}</AlertDialogTitle>
                    </AlertDialogHeader>
                    <AlertDialogFooter>
                      <AlertDialogCancel>{t("action.cancel")}</AlertDialogCancel>
                      <AlertDialogAction onClick={() => remove.mutate(s.id)}>{t("common.delete")}</AlertDialogAction>
                    </AlertDialogFooter>
                  </AlertDialogContent>
                </AlertDialog>
      <AdminSubscribersCard />
