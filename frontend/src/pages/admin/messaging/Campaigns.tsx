import { useEffect, useState } from "react";
import { useParams } from "react-router";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CalendarBlankIcon, EnvelopeSimpleIcon, NotePencilIcon, PaperPlaneTiltIcon, PlusIcon, TrashIcon, XCircleIcon } from "@phosphor-icons/react";
import { EmailBlockEditor } from "@/components/admin/EmailBlockEditor";
import { FormError } from "@/components/Field";
import { ListPage } from "@/components/ListPage";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";
import { defaultDesign, fromHtml, toHtml, toText, type EmailDesign } from "@/lib/admin/emailBlocks";
import { api, ApiError } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { useI18n } from "@/lib/i18n";

export interface Segment { statuses: string[]; client_group_id: string | null; product_ids: string[]; country: string | null; currency: string | null; with_active_service: boolean; customer_ids?: string[] }
export interface Campaign { id: string; name: string; subject: string; body: string; html?: string | null; segment: Partial<Segment>; status: "draft" | "scheduled" | "sending" | "sent" | "cancelled"; created_at: string; scheduled_at?: string | null; queued_at: string | null; finished_at: string | null; total: number; sent: number; failed: number; skipped: number }

/** Merge fields available in campaign HTML and plain-text bodies. */
export const CAMPAIGN_VARS = ["first_name", "last_name", "name", "email", "company_name", "city", "country", "company", "unsubscribe_url"] as const;

export const emptySegment = (): Segment => ({ statuses: ["active"], client_group_id: null, product_ids: [], country: null, currency: null, with_active_service: false });

const segmentCodeOrNull = (v: string | null) => (v && v.trim() ? v.trim().toUpperCase() : null);

/** Normalise a segment for the API: blank strings → null, upper-cased codes. */
export function cleanSegment(s: Segment): Segment {
  return { ...s, country: segmentCodeOrNull(s.country), currency: segmentCodeOrNull(s.currency) };
}

/** Build create/update payload: prefer design → html + text body. */
export function campaignPayload(input: { name: string; subject: string; body: string; html: string; design: EmailDesign | null; segment: Segment }) {
  const html = (input.design ? toHtml(input.design) : input.html).trim();
  const body = (input.design ? toText(input.design) : input.body).trim() || input.body.trim();
  return { name: input.name, subject: input.subject, body, html: html || null, segment: cleanSegment(input.segment) };
}

/** Percentage of recipients processed (sent+failed+skipped). */
export function progress(c: Pick<Campaign, "total" | "sent" | "failed" | "skipped">) {
  return c.total ? Math.round(((c.sent + c.failed + c.skipped) / c.total) * 100) : 0;
}

const STATUS = ["active", "inactive", "closed"] as const;
const errMsg = (e: unknown, tCode: (k: string) => string) => (e ? (e instanceof ApiError ? tCode(e.code) : String(e)) : null);

/** Session key the clients list uses to hand a selection to mail merge. */
export const MERGE_KEY = "pelty.mail_merge_ids";

/** Read and clear the mail-merge selection left by the clients list. */
export function takeMergeIds(store: Pick<Storage, "getItem" | "removeItem"> = sessionStorage): string[] {
  const raw = store.getItem(MERGE_KEY);
  store.removeItem(MERGE_KEY);
  try {
    const v: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

/** `datetime-local` value -> RFC 3339 (UTC), or null when empty/invalid. */
export function localToIso(v: string): string | null {
  if (!v) return null;
  const d = new Date(v);
  return Number.isNaN(d.getTime()) ? null : d.toISOString();
}

function ScheduleDialog({ c }: { c: Campaign }) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState("");
  const go = useMutation({
    mutationFn: () => api(`/admin/campaigns/${c.id}/schedule`, { method: "POST", body: { send_at: localToIso(at) ?? "" } }),
    onSuccess: () => { setOpen(false); void qc.invalidateQueries({ queryKey: ["admin", "campaigns"] }); },
  });
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (o) { setAt(""); go.reset(); } }}>
      <DialogTrigger asChild><Button size="sm" variant="outline"><CalendarBlankIcon aria-hidden />{t("campaign.schedule")}</Button></DialogTrigger>
      <DialogContent>
        <DialogHeader><DialogTitle>{t("campaign.schedule")}</DialogTitle><DialogDescription>{t("campaign.schedule_help")}</DialogDescription></DialogHeader>
        <div className="grid gap-1.5"><Label htmlFor="cmp-at">{t("campaign.send_at")}</Label><Input id="cmp-at" type="datetime-local" value={at} onChange={(e) => setAt(e.target.value)} /></div>
        <FormError message={errMsg(go.error, tCode)} />
        <DialogFooter><Button disabled={!localToIso(at) || go.isPending} onClick={() => go.mutate()}>{t("campaign.schedule")}</Button></DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function CampaignDialog({ c, mergeIds, onDone }: { c?: Campaign; mergeIds?: string[]; onDone?: () => void }) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(Boolean(mergeIds?.length));
  const [name, setName] = useState("");
  const [subject, setSubject] = useState("");
  const [body, setBody] = useState("");
  const [html, setHtml] = useState("");
  const [mode, setMode] = useState<"visual" | "code">("visual");
  // Mail-merge opens immediately; seed a design so the visual editor is ready.
  const [design, setDesign] = useState<EmailDesign | null>(() => (mergeIds?.length ? defaultDesign([...CAMPAIGN_VARS]) : null));
  const [seg, setSeg] = useState<Segment>(mergeIds?.length ? { ...emptySegment(), statuses: [], customer_ids: mergeIds } : emptySegment());
  const groups = useQuery({ queryKey: ["admin", "client-groups"], queryFn: () => api<{ items: { id: string; name: string }[] }>("/admin/client-groups"), enabled: open });
  const count = useMutation({ mutationFn: (s: Segment) => api<{ recipients: number }>("/admin/campaigns/preview", { method: "POST", body: cleanSegment(s) }) });
  const { mutate: recount } = count;
  useEffect(() => { if (open) recount(seg); }, [open, seg, recount]);
  const editDesign = (d: EmailDesign) => { setDesign(d); setHtml(toHtml(d)); };
  const resetEditor = () => {
    setName(c?.name ?? "");
    setSubject(c?.subject ?? "");
    setBody(c?.body ?? "");
    const h = c?.html ?? "";
    setHtml(h);
    const d = fromHtml(h);
    setDesign(d ?? (h.trim() ? null : defaultDesign([...CAMPAIGN_VARS])));
    setMode(d || !h.trim() ? "visual" : "code");
    setSeg({ ...emptySegment(), ...c?.segment, ...(mergeIds?.length ? { statuses: [], customer_ids: mergeIds } : {}) });
  };
  const save = useMutation({
    mutationFn: () => api(c ? `/admin/campaigns/${c.id}` : "/admin/campaigns", { method: c ? "PUT" : "POST", body: campaignPayload({ name, subject, body, html, design, segment: seg }) }),
    onSuccess: () => { setOpen(false); onDone?.(); void qc.invalidateQueries({ queryKey: ["admin", "campaigns"] }); },
  });
  const canSave = Boolean(name.trim() && subject.trim() && (design || body.trim() || html.trim()) && (seg.statuses.length > 0 || seg.customer_ids?.length));
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) onDone?.(); if (o) { resetEditor(); save.reset(); } }}>
      {!mergeIds?.length && <DialogTrigger asChild>{c ? <Button size="icon" variant="ghost" aria-label={t("common.edit")}><NotePencilIcon aria-hidden /></Button> : <Button><PlusIcon aria-hidden />{t("campaign.new")}</Button>}</DialogTrigger>}
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-5xl">
        <DialogHeader><DialogTitle>{c ? c.name : t("campaign.new")}</DialogTitle><DialogDescription>{t("campaign.vars_help")}</DialogDescription></DialogHeader>
        <div className="grid gap-3">
          <div className="grid gap-1.5"><Label htmlFor="cmp-name">{t("campaign.name")}</Label><Input id="cmp-name" maxLength={200} value={name} onChange={(e) => setName(e.target.value)} /></div>
          <div className="grid gap-1.5"><Label htmlFor="cmp-subj">{t("campaign.subject")}</Label><Input id="cmp-subj" maxLength={300} value={subject} onChange={(e) => setSubject(e.target.value)} /></div>
          <Tabs value={mode} onValueChange={(v) => setMode(v as "visual" | "code")}>
            <TabsList>
              <TabsTrigger value="visual" data-testid="campaign-mode-visual">{t("campaign.visual")}</TabsTrigger>
              <TabsTrigger value="code" data-testid="campaign-mode-code">{t("campaign.html_code")}</TabsTrigger>
            </TabsList>
          </Tabs>
          {mode === "visual" ? (
            design ? (
              <EmailBlockEditor design={design} vars={[...CAMPAIGN_VARS]} onChange={editDesign} />
            ) : (
              <div className="flex flex-col items-start gap-2 rounded-md border border-dashed p-4">
                <p className="text-sm text-muted-foreground">{html.trim() ? t("email_editor.custom_html_warning") : t("email_editor.start_hint")}</p>
                <Button type="button" data-testid="campaign-start-visual" onClick={() => editDesign(defaultDesign([...CAMPAIGN_VARS]))}>{t("email_editor.start")}</Button>
              </div>
            )
          ) : (
            <div className="grid gap-3">
              <div className="grid gap-1.5">
                <Label htmlFor="cmp-html">{t("campaign.html_code")}</Label>
                <Textarea id="cmp-html" rows={14} maxLength={100000} className="font-mono text-xs" value={html} onChange={(e) => setHtml(e.target.value)} spellCheck={false} />
              </div>
              <div className="grid gap-1.5">
                <Label htmlFor="cmp-body">{t("campaign.body")}</Label>
                <Textarea id="cmp-body" rows={6} maxLength={50000} className="font-mono" value={body} onChange={(e) => setBody(e.target.value)} />
                {design && <Button type="button" size="sm" variant="ghost" className="w-fit" onClick={() => setBody(toText(design))}>{t("email_editor.text_from_blocks")}</Button>}
              </div>
            </div>
          )}
          <fieldset className="grid gap-3 rounded-md border p-3">
            <legend className="px-1 text-sm font-medium">{t("campaign.segment")}</legend>
            {(seg.customer_ids?.length ?? 0) > 0 && (
              <div className="flex flex-wrap items-center gap-2 text-sm">
                <Badge variant="secondary">{t("campaign.selected_clients", { n: String(seg.customer_ids?.length ?? 0) })}</Badge>
                <Button size="sm" variant="ghost" onClick={() => setSeg({ ...seg, customer_ids: [], statuses: seg.statuses.length ? seg.statuses : ["active"] })}>{t("campaign.clear_selection")}</Button>
              </div>
            )}
            <div className="flex flex-wrap gap-4">
              {STATUS.map((s) => (
                <Label key={s} className="flex items-center gap-2 font-normal"><Checkbox checked={seg.statuses.includes(s)} onCheckedChange={() => setSeg({ ...seg, statuses: seg.statuses.includes(s) ? seg.statuses.filter((x) => x !== s) : [...seg.statuses, s] })} />{tCode(`status.${s}`)}</Label>
              ))}
            </div>
            <div className="grid gap-3 *:min-w-0 sm:grid-cols-3">
              <div className="grid gap-1.5">
                <Label>{t("campaign.group")}</Label>
                <Select value={seg.client_group_id ?? "any"} onValueChange={(v) => setSeg({ ...seg, client_group_id: v === "any" ? null : v })}>
                  <SelectTrigger aria-label={t("campaign.group")}><SelectValue /></SelectTrigger>
                  <SelectContent><SelectItem value="any">{t("campaign.any")}</SelectItem>{(groups.data?.items ?? []).map((g) => <SelectItem key={g.id} value={g.id}>{g.name}</SelectItem>)}</SelectContent>
                </Select>
              </div>
              <div className="grid gap-1.5"><Label htmlFor="cmp-country">{t("campaign.country")}</Label><Input id="cmp-country" maxLength={2} placeholder="RO" value={seg.country ?? ""} onChange={(e) => setSeg({ ...seg, country: e.target.value })} /></div>
              <div className="grid gap-1.5"><Label htmlFor="cmp-cur">{t("campaign.currency")}</Label><Input id="cmp-cur" maxLength={3} placeholder="EUR" value={seg.currency ?? ""} onChange={(e) => setSeg({ ...seg, currency: e.target.value })} /></div>
            </div>
            <Label className="flex items-center gap-2 font-normal"><Switch checked={seg.with_active_service} onCheckedChange={(v) => setSeg({ ...seg, with_active_service: v })} />{t("campaign.with_active_service")}</Label>
            <p className="text-sm text-muted-foreground">{count.data ? t("campaign.recipients_count", { n: String(count.data.recipients) }) : "…"}</p>
          </fieldset>
        </div>
        <FormError message={errMsg(save.error ?? count.error, tCode)} />
        <DialogFooter><Button disabled={!canSave || save.isPending} onClick={() => save.mutate()}>{t("common.save")}</Button></DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function AdminCampaignsPage() {
  const { t, tCode, lang } = useI18n();
  const qc = useQueryClient();
  const { data, isLoading } = useQuery({
    queryKey: ["admin", "campaigns"], queryFn: () => api<{ items: Campaign[] }>("/admin/campaigns"),
    refetchInterval: (q) => (q.state.data?.items.some((c) => c.status === "sending" || c.status === "scheduled") ? 5000 : false),
  });
  const [mergeIds, setMergeIds] = useState<string[]>(() => takeMergeIds());
  const unschedule = useMutation({ mutationFn: (id: string) => api(`/admin/campaigns/${id}/schedule`, { method: "DELETE" }), onSuccess: () => void qc.invalidateQueries({ queryKey: ["admin", "campaigns"] }) });
  const act = useMutation({ mutationFn: ({ id, op }: { id: string; op: "send" | "cancel" | "delete" }) => api(op === "delete" ? `/admin/campaigns/${id}` : `/admin/campaigns/${id}/${op}`, { method: op === "delete" ? "DELETE" : "POST" }), onSuccess: () => void qc.invalidateQueries({ queryKey: ["admin", "campaigns"] }) });
  return (
    <ListPage<Campaign>
      title={t("campaign.title")} description={t("campaign.subtitle")} actions={<CampaignDialog />}
      rows={data?.items} rowKey={(c) => c.id} loading={isLoading} emptyIcon={EnvelopeSimpleIcon} emptyTitle={t("campaign.empty")}
      columns={[
        { header: t("campaign.name"), primary: true, cell: (c) => <span className="flex flex-col"><span className="font-medium">{c.name}</span><span className="text-xs text-muted-foreground">{c.subject}</span></span> },
        { header: t("campaign.status"), cell: (c) => <span className="flex flex-col gap-1"><Badge variant={c.status === "sent" ? "default" : c.status === "sending" || c.status === "scheduled" ? "secondary" : "outline"}>{tCode(`campaign.status.${c.status}`)}</Badge>{c.status === "scheduled" && c.scheduled_at && <span className="text-xs text-muted-foreground">{formatDateTime(c.scheduled_at, lang)}</span>}</span> },
        { header: t("campaign.progress"), cell: (c) => c.total ? <span className="text-sm tabular-nums">{progress(c)}% · {t("campaign.stats", { sent: String(c.sent), failed: String(c.failed), skipped: String(c.skipped), total: String(c.total) })}</span> : "-" },
        { header: t("campaign.created"), cell: (c) => <span className="whitespace-nowrap text-muted-foreground">{formatDateTime(c.created_at, lang)}</span> },
        { header: "", cell: (c) => (
          <div className="flex justify-end gap-1">
            {c.status === "draft" && <><CampaignDialog c={c} /><Button size="sm" disabled={act.isPending} onClick={() => { if (window.confirm(t("campaign.confirm_send"))) act.mutate({ id: c.id, op: "send" }); }}><PaperPlaneTiltIcon aria-hidden />{t("campaign.send")}</Button><ScheduleDialog c={c} /></>}
            {c.status === "scheduled" && <Button size="sm" variant="outline" disabled={unschedule.isPending} onClick={() => unschedule.mutate(c.id)}>{t("campaign.unschedule")}</Button>}
            {(c.status === "draft" || c.status === "scheduled" || c.status === "sending") && <Button size="icon" variant="ghost" aria-label={t("campaign.cancel")} disabled={act.isPending} onClick={() => act.mutate({ id: c.id, op: "cancel" })}><XCircleIcon aria-hidden /></Button>}
            {c.status !== "sending" && c.status !== "scheduled" && <Button size="icon" variant="ghost" aria-label={t("common.delete")} disabled={act.isPending} onClick={() => act.mutate({ id: c.id, op: "delete" })}><TrashIcon aria-hidden /></Button>}
          </div>
        ) },
      ]}
    >
      {mergeIds.length > 0 && <CampaignDialog mergeIds={mergeIds} onDone={() => setMergeIds([])} />}
      <FormError message={errMsg(act.error, tCode)} />
    </ListPage>
  );
}

/** Client-area marketing e-mail preference. */
export function MarketingPrefCard() {
  const { t } = useI18n();
  const qc = useQueryClient();
  const { data } = useQuery({ queryKey: ["client", "marketing"], queryFn: () => api<{ opt_out: boolean }>("/client/marketing") });
  const set = useMutation({ mutationFn: (opt_out: boolean) => api("/client/marketing", { method: "PUT", body: { opt_out } }), onSuccess: () => { void qc.invalidateQueries({ queryKey: ["client", "marketing"] }); void qc.invalidateQueries({ queryKey: ["client", "email-prefs"] }); } });
  return (
    <Card>
      <CardHeader><CardTitle>{t("campaign.pref_title")}</CardTitle><CardDescription>{t("campaign.pref_help")}</CardDescription></CardHeader>
      <CardContent>
        <Label className="flex items-center gap-2"><Switch checked={data ? !data.opt_out : false} disabled={!data || set.isPending} onCheckedChange={(v) => set.mutate(!v)} />{t("campaign.pref_label")}</Label>
      </CardContent>
    </Card>
  );
}

/** Public unsubscribe page: shows the address, opts out only on click. */
export function UnsubscribePage() {
  const { t } = useI18n();
  const { token = "" } = useParams();
  const look = useQuery({ queryKey: ["unsubscribe", token], queryFn: () => api<{ email: string }>(`/unsubscribe/${token}`), retry: false });
  const go = useMutation({ mutationFn: () => api(`/unsubscribe/${token}`, { method: "POST" }) });
  return (
    <Card className="w-full max-w-md">
      <CardHeader><CardTitle>{t("campaign.unsub_title")}</CardTitle>{look.data && <CardDescription>{look.data.email}</CardDescription>}</CardHeader>
      <CardContent className="grid gap-3">
        {look.isError && <p className="text-sm text-destructive">{t("campaign.unsub_invalid")}</p>}
        {go.isSuccess ? <p className="text-sm">{t("campaign.unsub_done")}</p> : look.data && <Button disabled={go.isPending} onClick={() => go.mutate()}>{t("campaign.unsub_confirm")}</Button>}
      </CardContent>
    </Card>
  );
}
import { CalendarBlankIcon, EnvelopeSimpleIcon, FlaskIcon, NotePencilIcon, PaperPlaneTiltIcon, PlusIcon, TrashIcon, XCircleIcon } from "@phosphor-icons/react";
export interface Campaign { id: string; name: string; subject: string; body: string; segment: Partial<Segment>; status: "draft" | "scheduled" | "sending" | "sent" | "cancelled"; created_at: string; scheduled_at?: string | null; queued_at: string | null; finished_at: string | null; total: number; sent: number; failed: number; skipped: number; pending?: number }
export interface RecipientSample { customer_id: string; email: string; name: string }
export interface SegmentPreview { recipients: number; samples: RecipientSample[] }
export interface CampaignDryRun { dry_run: true; recipients: number; samples: RecipientSample[]; subject: string; text: string }
export interface CampaignSendJob { id: number; status: string; attempts: number; max_attempts: number; last_error: string | null; result: unknown; run_at: string; finished_at: string | null }
export interface CampaignProgress {
  campaign_id: string;
  status: string;
  total: number;
  sent: number;
  failed: number;
  skipped: number;
  pending: number;
  percent: number;
  queued_at: string | null;
  finished_at: string | null;
  open_jobs: number;
  job: CampaignSendJob | null;
/** True when a dry-run (or segment preview) has nobody to mail. */
export function emptyAudience(r: Pick<SegmentPreview, "recipients"> | null | undefined) {
  return (r?.recipients ?? 0) === 0;
  return {
    ...s,
    product_ids: Array.isArray(s.product_ids) ? s.product_ids : [],
    country: segmentCodeOrNull(s.country),
    currency: segmentCodeOrNull(s.currency),
/** Recipients still waiting to be mailed. */
export function pendingOf(c: Pick<Campaign, "total" | "sent" | "failed" | "skipped" | "pending">) {
  if (typeof c.pending === "number") return Math.max(0, c.pending);
  return Math.max(0, c.total - c.sent - c.failed - c.skipped);
function AudiencePreview({ preview, subject, text }: { preview: Pick<SegmentPreview, "recipients" | "samples">; subject?: string; text?: string }) {
    <div className="grid gap-2 text-sm">
      <p className={emptyAudience(preview) ? "text-destructive" : "text-muted-foreground"}>
        {emptyAudience(preview) ? t("campaign.no_recipients") : t("campaign.would_send", { n: String(preview.recipients) })}
      </p>
      {preview.samples.length > 0 && (
        <div className="grid gap-1">
          <p className="font-medium">{t("campaign.sample_recipients")}</p>
          <ul className="grid gap-0.5 text-muted-foreground">
            {preview.samples.map((s) => (
              <li key={s.customer_id} className="flex flex-wrap justify-between gap-2"><span>{s.name || "—"}</span><span className="break-all">{s.email}</span></li>
            ))}
          </ul>
      )}
      {(subject != null || text != null) && (
        <div className="grid gap-1 rounded-md border p-3">
          <p className="font-medium">{t("campaign.sample_message")}</p>
          {subject != null && <p className="font-medium">{subject}</p>}
          {text != null && <pre className="whitespace-pre-wrap break-words font-sans text-muted-foreground">{text}</pre>}
      )}
    </div>
function SendDialog({ c }: { c: Campaign }) {
  const dry = useMutation({ mutationFn: () => api<CampaignDryRun>(`/admin/campaigns/${c.id}/dry-run`, { method: "POST" }) });
  const { mutate: runDry } = dry;
  useEffect(() => { if (open) runDry(); }, [open, runDry]);
  const send = useMutation({
    mutationFn: () => api(`/admin/campaigns/${c.id}/send`, { method: "POST" }),
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (o) { dry.reset(); send.reset(); } }}>
      <DialogTrigger asChild><Button size="sm"><PaperPlaneTiltIcon aria-hidden />{t("campaign.send")}</Button></DialogTrigger>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("campaign.send")}</DialogTitle>
          <DialogDescription>{t("campaign.dry_run_help")}</DialogDescription>
        </DialogHeader>
        {dry.data ? <AudiencePreview preview={dry.data} subject={dry.data.subject} text={dry.data.text} /> : <p className="text-sm text-muted-foreground">…</p>}
        <FormError message={errMsg(dry.error ?? send.error, tCode)} />
        <DialogFooter className="gap-2 sm:justify-between">
          <Button type="button" variant="outline" disabled={dry.isPending} onClick={() => dry.mutate()}><FlaskIcon aria-hidden />{t("campaign.dry_run")}</Button>
          <Button disabled={!dry.data || emptyAudience(dry.data) || send.isPending} onClick={() => send.mutate()}>
            <PaperPlaneTiltIcon aria-hidden />
            {dry.data ? t("campaign.confirm_send_n", { n: String(dry.data.recipients) }) : t("campaign.confirm_send")}
          </Button>
        </DialogFooter>
function SendProgressBar({ value, label }: { value: number; label: string }) {
    <progress
      className="h-2 w-full overflow-hidden rounded-full accent-primary [&::-webkit-progress-bar]:rounded-full [&::-webkit-progress-bar]:bg-muted [&::-webkit-progress-value]:rounded-full [&::-webkit-progress-value]:bg-primary [&::-moz-progress-bar]:bg-primary"
      value={value}
      max={100}
      aria-label={label}
    />
function SendProgressCell({ c }: { c: Campaign }) {
  const pct = progress(c);
  const pending = pendingOf(c);
  const live = useQuery({
    queryKey: ["admin", "campaigns", c.id, "progress"],
    queryFn: () => api<CampaignProgress>(`/admin/campaigns/${c.id}/progress`),
    enabled: open || c.status === "sending",
    refetchInterval: (q) => (q.state.data?.status === "sending" || c.status === "sending" ? 2000 : false),
  const p = live.data;
  if (!c.total && c.status !== "sending") return <span className="text-muted-foreground">-</span>;
    <div className="grid min-w-[11rem] gap-1">
      <SendProgressBar value={p?.percent ?? pct} label={t("campaign.progress")} />
      <span className="text-xs tabular-nums text-muted-foreground">
        {t("campaign.stats_pending", {
          percent: String(p?.percent ?? pct),
          sent: String(p?.sent ?? c.sent),
          failed: String(p?.failed ?? c.failed),
          skipped: String(p?.skipped ?? c.skipped),
          pending: String(p?.pending ?? pending),
          total: String(p?.total ?? c.total),
        })}
      </span>
      {(c.status === "sending" || c.status === "sent" || c.status === "cancelled") && (
        <Dialog open={open} onOpenChange={setOpen}>
          <DialogTrigger asChild>
            <Button size="sm" variant="ghost" className="h-auto justify-start px-0 py-0 text-xs font-normal text-muted-foreground hover:text-foreground">
              {t("campaign.job_details")}
            </Button>
          </DialogTrigger>
          <DialogContent className="sm:max-w-md">
            <DialogHeader>
              <DialogTitle>{t("campaign.job_details")}</DialogTitle>
              <DialogDescription>{t("campaign.job_help")}</DialogDescription>
            </DialogHeader>
            {p ? (
              <div className="grid gap-3 text-sm">
                <SendProgressBar value={p.percent} label={t("campaign.progress")} />
                <p className="tabular-nums">{t("campaign.stats_pending", {
                  percent: String(p.percent),
                  sent: String(p.sent),
                  failed: String(p.failed),
                  skipped: String(p.skipped),
                  pending: String(p.pending),
                  total: String(p.total),
                })}</p>
                <dl className="grid gap-1 text-muted-foreground">
                  <div className="flex justify-between gap-2"><dt>{t("campaign.status")}</dt><dd>{tCode(`campaign.status.${p.status}`)}</dd></div>
                  {p.queued_at && <div className="flex justify-between gap-2"><dt>{t("campaign.queued_at")}</dt><dd>{formatDateTime(p.queued_at, lang)}</dd></div>}
                  {p.finished_at && <div className="flex justify-between gap-2"><dt>{t("campaign.finished_at")}</dt><dd>{formatDateTime(p.finished_at, lang)}</dd></div>}
                  <div className="flex justify-between gap-2"><dt>{t("campaign.open_jobs")}</dt><dd className="tabular-nums">{p.open_jobs}</dd></div>
                </dl>
                {p.job ? (
                  <dl className="grid gap-1 rounded-md border p-3 text-muted-foreground">
                    <div className="flex justify-between gap-2"><dt>{t("campaign.job_status")}</dt><dd>{p.job.status}</dd></div>
                    <div className="flex justify-between gap-2"><dt>{t("campaign.job_attempts")}</dt><dd className="tabular-nums">{p.job.attempts}/{p.job.max_attempts}</dd></div>
                    <div className="flex justify-between gap-2"><dt>{t("campaign.job_run_at")}</dt><dd>{formatDateTime(p.job.run_at, lang)}</dd></div>
                    {p.job.last_error && <div className="grid gap-0.5"><dt>{t("campaign.job_error")}</dt><dd className="break-words text-destructive">{p.job.last_error}</dd></div>}
                  </dl>
                ) : (
                  <p className="text-muted-foreground">{t("campaign.job_none")}</p>
                )}
              <p className="text-sm text-muted-foreground">…</p>
            <FormError message={errMsg(live.error, tCode)} />
          </DialogContent>
        </Dialog>
      )}
    </div>
  const products = useQuery({ queryKey: ["admin", "catalog", "products"], queryFn: () => api<{ items: { id: string; name: string }[] }>("/admin/catalog/products"), enabled: open });
  const count = useMutation({ mutationFn: (s: Segment) => api<SegmentPreview>("/admin/campaigns/preview", { method: "POST", body: cleanSegment(s) }) });
  const toggleProduct = (id: string) => {
    const ids = seg.product_ids.includes(id) ? seg.product_ids.filter((x) => x !== id) : [...seg.product_ids, id];
    setSeg({ ...seg, product_ids: ids });
    mutationFn: () => api(c ? `/admin/campaigns/${c.id}` : "/admin/campaigns", { method: c ? "PUT" : "POST", body: { name, subject, body, segment: cleanSegment(seg) } }),
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) onDone?.(); if (o) { setName(c?.name ?? ""); setSubject(c?.subject ?? ""); setBody(c?.body ?? ""); setSeg({ ...emptySegment(), ...c?.segment, product_ids: c?.segment?.product_ids ?? [] }); save.reset(); } }}>
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
          <div className="grid gap-1.5"><Label htmlFor="cmp-body">{t("campaign.body")}</Label><Textarea id="cmp-body" rows={8} value={body} onChange={(e) => setBody(e.target.value)} /></div>
            <div className="grid gap-1.5">
              <Label>{t("campaign.status_filter")}</Label>
              <div className="flex flex-wrap gap-4">
                {STATUS.map((s) => (
                  <Label key={s} className="flex items-center gap-2 font-normal"><Checkbox checked={seg.statuses.includes(s)} onCheckedChange={() => setSeg({ ...seg, statuses: seg.statuses.includes(s) ? seg.statuses.filter((x) => x !== s) : [...seg.statuses, s] })} />{tCode(`status.${s}`)}</Label>
                ))}
            <div className="grid gap-1.5">
              <Label>{t("campaign.products")}</Label>
              <p className="text-xs text-muted-foreground">{t("campaign.products_help")}</p>
              <div className="flex max-h-40 flex-wrap gap-3 overflow-y-auto">
                <Label className="flex items-center gap-2 font-normal"><Checkbox checked={seg.product_ids.length === 0} onCheckedChange={() => setSeg({ ...seg, product_ids: [] })} />{t("campaign.any")}</Label>
                {(products.data?.items ?? []).map((p) => (
                  <Label key={p.id} className="flex items-center gap-2 font-normal"><Checkbox checked={seg.product_ids.includes(p.id)} onCheckedChange={() => toggleProduct(p.id)} />{p.name}</Label>
                ))}
            {count.data ? <AudiencePreview preview={count.data} /> : <p className="text-sm text-muted-foreground">…</p>}
        <DialogFooter><Button disabled={!name.trim() || !subject.trim() || !body.trim() || (seg.statuses.length === 0 && !seg.customer_ids?.length) || save.isPending} onClick={() => save.mutate()}>{t("common.save")}</Button></DialogFooter>
    refetchInterval: (q) => (q.state.data?.items.some((c) => c.status === "sending" || c.status === "scheduled") ? 2000 : false),
  const act = useMutation({ mutationFn: ({ id, op }: { id: string; op: "cancel" | "delete" }) => api(op === "delete" ? `/admin/campaigns/${id}` : `/admin/campaigns/${id}/${op}`, { method: op === "delete" ? "DELETE" : "POST" }), onSuccess: () => void qc.invalidateQueries({ queryKey: ["admin", "campaigns"] }) });
        { header: t("campaign.progress"), cell: (c) => <SendProgressCell c={c} /> },
            {c.status === "draft" && <><CampaignDialog c={c} /><SendDialog c={c} /><ScheduleDialog c={c} /></>}
export interface SegmentStatusCounts { active: number; inactive: number; closed: number }
export interface SegmentPreview { recipients: number; by_status: SegmentStatusCounts; opted_out: number; dry_run: boolean }
export interface Segment { statuses: string[]; client_group_id: string | null; client_group_ids: string[]; product_ids: string[]; country: string | null; currency: string | null; with_active_service: boolean; customer_ids?: string[] }
export interface Campaign { id: string; name: string; subject: string; body: string; segment: Partial<Segment>; status: "draft" | "scheduled" | "sending" | "sent" | "cancelled"; created_at: string; scheduled_at?: string | null; queued_at: string | null; finished_at: string | null; total: number; sent: number; failed: number; skipped: number }
export const emptySegment = (): Segment => ({ statuses: ["active"], client_group_id: null, client_group_ids: [], product_ids: [], country: null, currency: null, with_active_service: false });
/** Merge legacy single group into `client_group_ids` and drop duplicates. */
export function normalizeGroupIds(s: Pick<Segment, "client_group_id" | "client_group_ids">): string[] {
  const ids = [...(s.client_group_ids ?? [])];
  if (s.client_group_id && !ids.includes(s.client_group_id)) ids.push(s.client_group_id);
  return ids;
/** Normalise a segment for the API: blank strings → null, upper-cased codes, multi-group. */
  const client_group_ids = normalizeGroupIds(s);
    client_group_ids,
    client_group_id: null,
/** Confirm copy for send / schedule with a dry-run recipient count. */
export function confirmSendMessage(base: string, preview: Pick<SegmentPreview, "recipients" | "opted_out"> | null | undefined): string {
  if (!preview) return base;
  return `${base} (${preview.recipients}${preview.opted_out ? ` · ${preview.opted_out}` : ""})`;
  const dry = useMutation({ mutationFn: () => api<SegmentPreview>(`/admin/campaigns/${c.id}/dry-run`, { method: "POST" }) });
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (o) { setAt(""); go.reset(); dry.reset(); dry.mutate(); } }}>
        <p className="text-sm text-muted-foreground">{dry.data ? t("campaign.recipients_count", { n: String(dry.data.recipients) }) : "…"}</p>
        <FormError message={errMsg(go.error ?? dry.error, tCode)} />
        <DialogFooter><Button disabled={!localToIso(at) || go.isPending || (dry.data?.recipients ?? 0) < 1} onClick={() => go.mutate()}>{t("campaign.schedule")}</Button></DialogFooter>
  const groupIds = normalizeGroupIds(seg);
  const toggleGroup = (id: string) => {
    const next = groupIds.includes(id) ? groupIds.filter((x) => x !== id) : [...groupIds, id];
    setSeg({ ...seg, client_group_ids: next, client_group_id: null });
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) onDone?.(); if (o) { setName(c?.name ?? ""); setSubject(c?.subject ?? ""); setBody(c?.body ?? ""); const raw = { ...emptySegment(), ...c?.segment }; setSeg({ ...raw, client_group_ids: normalizeGroupIds(raw) }); save.reset(); } }}>
              <Label>{t("campaign.group")}</Label>
                <Label className="flex items-center gap-2 font-normal"><Checkbox checked={groupIds.length === 0} onCheckedChange={() => setSeg({ ...seg, client_group_ids: [], client_group_id: null })} />{t("campaign.any")}</Label>
                {(groups.data?.items ?? []).map((g) => (
                  <Label key={g.id} className="flex items-center gap-2 font-normal"><Checkbox checked={groupIds.includes(g.id)} onCheckedChange={() => toggleGroup(g.id)} />{g.name}</Label>
            <div className="grid gap-3 *:min-w-0 sm:grid-cols-2">
            <div className="grid gap-1 text-sm text-muted-foreground">
              <p>{count.data ? t("campaign.recipients_count", { n: String(count.data.recipients) }) : "…"}</p>
              {count.data && (
                <p>{t("campaign.preview_breakdown", {
                  active: String(count.data.by_status.active),
                  inactive: String(count.data.by_status.inactive),
                  closed: String(count.data.by_status.closed),
                  opted_out: String(count.data.opted_out),
              )}
  const sendNow = useMutation({
    mutationFn: async (id: string) => {
      const preview = await api<SegmentPreview>(`/admin/campaigns/${id}/dry-run`, { method: "POST" });
      const msg = t("campaign.confirm_send_count", { n: String(preview.recipients), opted_out: String(preview.opted_out) });
      if (!window.confirm(msg)) return null;
      return api(`/admin/campaigns/${id}/send`, { method: "POST" });
    },
    onSuccess: (r) => { if (r) void qc.invalidateQueries({ queryKey: ["admin", "campaigns"] }); },
            {c.status === "draft" && <><CampaignDialog c={c} /><Button size="sm" disabled={act.isPending || sendNow.isPending} onClick={() => sendNow.mutate(c.id)}><PaperPlaneTiltIcon aria-hidden />{t("campaign.send")}</Button><ScheduleDialog c={c} /></>}
      <FormError message={errMsg(act.error ?? sendNow.error, tCode)} />
