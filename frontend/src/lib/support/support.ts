/** Support desk types and pure helpers (tested in support.test.ts). */
export interface Ticket {
  id: string; number: number; customer_id: string; customer_name: string; customer_email: string;
  department_id: string; department_name: string; service_id: string | null; assigned_to: string | null;
  subject: string; status: string; priority: string; created_at: string; last_reply_at: string; closed_at: string | null;
  first_response_at: string | null; rating: number | null; rating_comment: string; merged_into: string | null;
  escalated_at?: string | null;
}
export interface Attachment { id: string; filename: string; size_bytes: number }
export interface Message {
  id: string; author_name: string | null; is_staff: boolean; is_internal: boolean; body: string; created_at: string; edited_at?: string | null; attachments: Attachment[];
}
export interface TicketDetail { ticket: Ticket; messages: Message[]; tags: string[] }
export interface Department { id: string; name: string; description: string; is_active: boolean; sort_order: number }
export interface Canned { id: string; title: string; body: string; department_id: string | null; category: string }
export interface Staff { id: string; email: string; display_name: string }
export interface Rule {
  id: string; name: string; department_id: string | null; statuses: string[]; priority: string | null; after_minutes: number;
  set_priority: string | null; set_department: string | null; assign_to: string | null; assign_role: string | null; add_tag: string | null; is_active: boolean;
}
export interface DeptEscalation {
  id: string; email: string; sla_first_response_minutes: number | null;
  escalate_after_minutes: number | null; escalate_to_department: string | null; escalate_to_role: string | null;
}
export interface SlaRow {
  department_id: string; department_name: string; sla_first_response_minutes: number | null; tickets: number; responded: number;
  avg_first_response_minutes: number | null; within_sla: number | null; breached_open: number | null; ratings: number; avg_rating: string | null;
}

export const STATUSES = ["open", "answered", "customer_reply", "on_hold", "closed"] as const;
export const PRIORITIES = ["low", "medium", "high", "urgent"] as const;

/** Same normalisation as the server: lowercase, spaces → dashes, dedupe, drop invalid. */
export function parseTags(input: string): string[] {
  const out = new Set<string>();
  for (const raw of input.split(",")) {
    const t = raw.trim().toLowerCase().replace(/ /g, "-");
    if (/^[a-z0-9][a-z0-9_-]{0,39}$/.test(t)) out.add(t);
  }
  return [...out].toSorted();
}

/** Percentage of responded tickets within SLA, or null when no SLA / no data. */
export function slaPercent(r: Pick<SlaRow, "within_sla" | "responded">): number | null {
  if (r.within_sla == null || r.responded === 0) return null;
  return Math.round((r.within_sla / r.responded) * 100);
}

/** Minutes as a compact "1h 5m" / "45m" / "2d 3h" string. */
export function minutes(m: number | null): string {
  if (m == null) return "-";
  if (m < 60) return `${m}m`;
  if (m < 1440) return `${Math.floor(m / 60)}h${m % 60 ? ` ${m % 60}m` : ""}`;
  const h = Math.floor((m % 1440) / 60);
  return `${Math.floor(m / 1440)}d${h ? ` ${h}h` : ""}`;
}

export function priorityVariant(p: string): "destructive" | "default" | "secondary" | "outline" {
  return p === "urgent" ? "destructive" : p === "high" ? "default" : p === "low" ? "outline" : "secondary";
}

/** Ratable by the client: closed, not merged, not yet rated (WHMCS post-close feedback). */
export function canRate(t: Pick<Ticket, "status" | "merged_into" | "rating">): boolean {
  return t.status === "closed" && t.merged_into == null && t.rating == null;
}

/** Groups canned replies for the ticket picker (empty category last). */
export function cannedByCategory(items: Canned[]): { key: string; items: Canned[] }[] {
  const groups = new Map<string, Canned[]>();
  for (const c of items) {
    const key = c.category?.trim() ?? "";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push(c);
  }
  return [...groups.entries()].toSorted((a, b) => {
    if (a[0] === "") return 1;
    if (b[0] === "") return -1;
    return a[0].localeCompare(b[0]);
  }).map(([key, grouped]) => ({ key, items: grouped }));
}

export function appendCannedBody(current: string, body: string): string {
  const text = body.trim();
  if (!text) return current;
  const base = current.trimEnd();
  return base ? `${base}\n\n${text}` : text;
}

/** Resolve merge target by public ticket number; rejects self and merged tickets. */
export function findMergeTarget(
  items: Pick<Ticket, "id" | "number" | "subject" | "merged_into">[],
  ticketNumber: string,
  currentId: string,
): Pick<Ticket, "id" | "number" | "subject"> | null {
  const n = ticketNumber.trim();
  if (!n) return null;
  const hit = items.find((x) => String(x.number) === n && x.id !== currentId && x.merged_into == null);
  return hit ? { id: hit.id, number: hit.number, subject: hit.subject } : null;
}

export type BadgeVariant = "default" | "secondary" | "destructive" | "outline";
export interface TicketStatusRow { slug: string; name: string; color: BadgeVariant; sort_order: number; awaiting_staff: boolean; builtin: boolean }
export interface TicketTagRow { tag: string; name: string; color: BadgeVariant; tickets: number; created_at: string }

/** Custom name wins; built-ins fall back to their translation, unknown slugs to the slug. */
export function statusLabel(row: TicketStatusRow | undefined, slug: string, translate: (code: string) => string): string {
  if (row?.name) return row.name;
  if (row?.builtin || (STATUSES as readonly string[]).includes(slug)) return translate(`tickets.status.${slug}`);
  return slug;
}

export function statusSlugValid(s: string): boolean {
  return /^[a-z][a-z0-9_]{1,31}$/.test(s);
}

/** Text sent to the KB suggestion endpoint, or null when too short to search. */
export function suggestText(subject: string, body: string): string | null {
  const s = `${subject} ${body.slice(0, 200)}`.trim();
  return /[\p{L}\p{N}]{3,}/u.test(s) ? s.slice(0, 300) : null;
}

export interface CsatSummary { ratings: number; avg_rating: string | null; csat: string | null; rated_tickets_share: string | null; r1: number; r2: number; r3: number; r4: number; r5: number }
export interface CsatGroup { id: string | null; name: string; ratings: number; avg_rating: string | null; csat: string | null }
export interface CsatComment { ticket_id: string; number: number; subject: string; customer_name: string; staff_name: string | null; rating: number; comment: string; rated_at: string }
export interface CsatReport { summary: CsatSummary; by_department: CsatGroup[]; by_staff: CsatGroup[]; comments: CsatComment[] }

/** [stars, count, percent] from 5 down to 1; percents are whole numbers. */
export function distribution(s: CsatSummary): [number, number, number][] {
  const counts = [s.r5, s.r4, s.r3, s.r2, s.r1];
  return counts.map((n, i) => [5 - i, n, s.ratings ? Math.round((100 * n) / s.ratings) : 0]);
}

/** SLA policy (department × priority); null scope fields mean "any". */
export interface SlaPolicy {
  id: string; department_id: string | null; priority: string | null; first_response_minutes: number | null; resolution_minutes: number | null;
  warn_percent: number; escalate_priority: string | null; escalate_to: string | null; escalate_department: string | null; updated_at: string;
}
export type SlaPolicyDraft = Omit<SlaPolicy, "id" | "updated_at">;
export type SlaState = "ok" | "warning" | "breached" | "met" | "missed";
export interface SlaTarget { due_at: string; state: SlaState }
export interface TicketSlaInfo { policy_id: string | null; first_response: SlaTarget | null; resolution: SlaTarget | null; paused: boolean }
export interface SlaAtRisk {
  ticket_id: string; number: number; subject: string; priority: string; status: string; assigned_to: string | null; department_id: string | null;
  fr_due: string | null; res_due: string | null; state: "warning" | "breached";
}

export const blankSlaPolicy: SlaPolicyDraft = {
  department_id: null, priority: null, first_response_minutes: 240, resolution_minutes: null, warn_percent: 80,
  escalate_priority: null, escalate_to: null, escalate_department: null,
};

const MAX_SLA = 525_600;
const okMinutes = (m: number | null) => m == null || (Number.isInteger(m) && m >= 1 && m <= MAX_SLA);

/** Mirrors the server: at least one target, 1..525600 minutes, resolution ≥ first response, warn 1..99 %. */
export function slaPolicyValid(d: SlaPolicyDraft): boolean {
  if (d.first_response_minutes == null && d.resolution_minutes == null) return false;
  if (!okMinutes(d.first_response_minutes) || !okMinutes(d.resolution_minutes)) return false;
  if (!Number.isInteger(d.warn_percent) || d.warn_percent < 1 || d.warn_percent > 99) return false;
  if (d.first_response_minutes != null && d.resolution_minutes != null && d.resolution_minutes < d.first_response_minutes) return false;
  return true;
}

/** "" → null, otherwise the integer (NaN stays NaN so validation fails). */
export function minutesInput(v: string): number | null {
  return v.trim() === "" ? null : Number(v);
}

/** Specificity rank, matching the server's tie-break: department+priority > department > priority > catch-all. */
export function slaSpecificity(p: Pick<SlaPolicy, "department_id" | "priority">): number {
  return (p.department_id ? 2 : 0) + (p.priority ? 1 : 0);
}

export function slaStateVariant(s: SlaState): "destructive" | "default" | "secondary" | "outline" {
  if (s === "breached" || s === "missed") return "destructive";
  if (s === "warning") return "default";
  return s === "met" ? "secondary" : "outline";
}

/** Signed minutes until `due` (negative when overdue). */
export function minutesUntil(due: string, now: number = Date.now()): number {
  return Math.round((new Date(due).getTime() - now) / 60_000);
}

export type AssignMode = "keep" | "self" | "user" | "unassign";
export interface TicketMacro {
  id: string; name: string; description: string; department_id: string | null; reply_body: string; reply_internal: boolean;
  set_status: string | null; set_priority: string | null; assign_mode: AssignMode; assign_to: string | null; set_department: string | null;
  add_tags: string[]; is_active: boolean; sort_order: number; uses: number; updated_at: string;
}
export type MacroDraft = Omit<TicketMacro, "id" | "uses" | "updated_at">;
export interface OfferedMacro extends TicketMacro { rendered_body: string }

export const blankMacro: MacroDraft = {
  name: "", description: "", department_id: null, reply_body: "", reply_internal: false, set_status: null, set_priority: null,
  assign_mode: "keep", assign_to: null, set_department: null, add_tags: [], is_active: true, sort_order: 0,
};

/** Canonical Pelty brace placeholders (without surrounding `{…}`). */
export const MACRO_PLACEHOLDERS = ["customer_name", "customer_first_name", "customer_email", "ticket_number", "ticket_subject", "department", "staff_name"] as const;

/** WHMCS-compatible forms also expanded when inserting macros / sending staff replies. */
export const MACRO_MERGE_ALIASES = [
  "{$client_name}",
  "{$client_first_name}",
  "{$client_last_name}",
  "{$client_email}",
  "{$ticket_id}",
  "{$ticket_subject}",
  "{$ticket_department}",
  "{$ticket_priority}",
  "{$ticket_status}",
  "[NAME]",
  "[FIRSTNAME]",
  "[EMAIL]",
] as const;

/** Mirrors the server: a name, and at least one action. */
export function macroValid(d: MacroDraft): boolean {
  const name = d.name.trim();
  if (!name || name.length > 100 || d.description.length > 500 || d.reply_body.length > 20000) return false;
  if (d.assign_mode === "user" && !d.assign_to) return false;
  return macroActions(d).length > 0;
}

/** What a macro does, as i18n codes (with params) in the order it runs. */
export function macroActions(d: Pick<MacroDraft, "reply_body" | "reply_internal" | "set_status" | "set_priority" | "assign_mode" | "set_department" | "add_tags">): string[] {
  const out: string[] = [];
  if (d.reply_body.trim()) out.push(d.reply_internal ? "macros.do.note" : "macros.do.reply");
  if (d.set_status) out.push("macros.do.status");
  if (d.set_priority) out.push("macros.do.priority");
  if (d.assign_mode !== "keep") out.push(`macros.do.assign_${d.assign_mode}`);
  if (d.set_department) out.push("macros.do.department");
  if (d.add_tags.length) out.push("macros.do.tags");
  return out;
}
export interface Canned {
  id: string; title: string; body: string; department_id: string | null; category: string;
  sort_order: number; uses: number; updated_at?: string;
/** Same placeholders as macros — expanded when inserting a canned reply. */
export const CANNED_PLACEHOLDERS = MACRO_PLACEHOLDERS;
export interface Department {
  id: string; name: string; description: string; is_active: boolean; sort_order: number;
  /** Present on client department lists when the department publishes hours. */
  is_open?: boolean; has_hours?: boolean;
export interface DepartmentHoursWindow { day: number; start_minute: number; end_minute: number }
export interface DepartmentHours { hours: DepartmentHoursWindow[]; is_open: boolean }
export interface Canned { id: string; title: string; body: string; department_id: string | null }
/** Ratable by the client: answered at least once, not merged, not yet rated. */
export function canRate(t: Pick<Ticket, "first_response_at" | "merged_into" | "rating">): boolean {
  return t.first_response_at != null && t.merged_into == null && t.rating == null;
export interface TicketSlaInfo {
  policy_id: string | null; first_response: SlaTarget | null; resolution: SlaTarget | null; paused: boolean;
  /** Due times count only weekday open minutes when true. */
  business_hours?: boolean;
  /** Present on admin lists when overdue highlighting is enabled. */
  sla_state?: SlaState | null;
/** WHMCS-style priority SLA hours (null = unset). */
export interface PrioritySlaTarget {
  priority: (typeof PRIORITIES)[number] | string;
  response_hours: number | null;
  resolve_hours: number | null;
export interface PrioritySlaSettings {
  highlight_overdue: boolean;
  targets: PrioritySlaTarget[];
export const MAX_SLA_HOURS = 8_760;
const okHours = (h: number | null) => h == null || (Number.isInteger(h) && h >= 1 && h <= MAX_SLA_HOURS);
/** Mirrors the server: hours 1..8760, resolve ≥ response when both set. */
export function prioritySlaValid(s: PrioritySlaSettings): boolean {
  if (!Array.isArray(s.targets) || s.targets.length > PRIORITIES.length) return false;
  const seen = new Set<string>();
  for (const t of s.targets) {
    if (!(PRIORITIES as readonly string[]).includes(t.priority) || seen.has(t.priority)) return false;
    seen.add(t.priority);
    if (!okHours(t.response_hours) || !okHours(t.resolve_hours)) return false;
    if (t.response_hours != null && t.resolve_hours != null && t.resolve_hours < t.response_hours) return false;
export function hoursInput(v: string): number | null {
/** Row highlight class when overdue highlighting is on. */
export function slaRowClass(t: Pick<Ticket, "sla_state">): string | undefined {
  if (t.sla_state === "breached") return "bg-destructive/10";
  if (t.sla_state === "warning") return "bg-amber-500/10";
  return undefined;
export function blankPrioritySla(): PrioritySlaSettings {
  return {
    highlight_overdue: false,
    targets: PRIORITIES.map((priority) => ({ priority, response_hours: null, resolve_hours: null })),
  };
	id: string;
	number: number;
	customer_id: string;
	customer_name: string;
	customer_email: string;
	department_id: string;
	department_name: string;
	service_id: string | null;
	assigned_to: string | null;
	subject: string;
	status: string;
	priority: string;
	created_at: string;
	last_reply_at: string;
	closed_at: string | null;
	first_response_at: string | null;
	rating: number | null;
	rating_comment: string;
	merged_into: string | null;
export interface Attachment {
	id: string;
	filename: string;
	size_bytes: number;
	id: string;
	author_name: string | null;
	is_staff: boolean;
	is_internal: boolean;
	body: string;
	created_at: string;
	edited_at?: string | null;
	attachments: Attachment[];
export interface TicketDetail {
	ticket: Ticket;
	messages: Message[];
	tags: string[];
	id: string;
	name: string;
	description: string;
	is_active: boolean;
	sort_order: number;
	id: string;
	title: string;
	body: string;
	department_id: string | null;
export interface Staff {
	id: string;
	email: string;
	display_name: string;
	id: string;
	name: string;
	department_id: string | null;
	statuses: string[];
	priority: string | null;
	after_minutes: number;
	set_priority: string | null;
	set_department: string | null;
	assign_to: string | null;
	add_tag: string | null;
	is_active: boolean;
	department_id: string;
	department_name: string;
	sla_first_response_minutes: number | null;
	tickets: number;
	responded: number;
	avg_first_response_minutes: number | null;
	within_sla: number | null;
	breached_open: number | null;
	ratings: number;
	avg_rating: string | null;
export const STATUSES = [
	"open",
	"answered",
	"customer_reply",
	"on_hold",
	"closed",
	const out = new Set<string>();
	for (const raw of input.split(",")) {
		const t = raw.trim().toLowerCase().replace(/ /g, "-");
		if (/^[a-z0-9][a-z0-9_-]{0,39}$/.test(t)) out.add(t);
	}
	return [...out].toSorted();
export function slaPercent(
	r: Pick<SlaRow, "within_sla" | "responded">,
): number | null {
	if (r.within_sla == null || r.responded === 0) return null;
	return Math.round((r.within_sla / r.responded) * 100);
	if (m == null) return "-";
	if (m < 60) return `${m}m`;
	if (m < 1440) return `${Math.floor(m / 60)}h${m % 60 ? ` ${m % 60}m` : ""}`;
	const h = Math.floor((m % 1440) / 60);
	return `${Math.floor(m / 1440)}d${h ? ` ${h}h` : ""}`;
export function priorityVariant(
	p: string,
): "destructive" | "default" | "secondary" | "outline" {
	return p === "urgent"
		? "destructive"
		: p === "high"
			? "default"
			: p === "low"
				? "outline"
				: "secondary";
export function canRate(
	t: Pick<Ticket, "first_response_at" | "merged_into" | "rating">,
): boolean {
	return (
		t.first_response_at != null && t.merged_into == null && t.rating == null
	);
export interface TicketStatusRow {
	slug: string;
	name: string;
	color: BadgeVariant;
	sort_order: number;
	awaiting_staff: boolean;
	builtin: boolean;
export function statusLabel(
	row: TicketStatusRow | undefined,
	slug: string,
	translate: (code: string) => string,
): string {
	if (row?.name) return row.name;
	if (row?.builtin || (STATUSES as readonly string[]).includes(slug))
		return translate(`tickets.status.${slug}`);
	return slug;
	return /^[a-z][a-z0-9_]{1,31}$/.test(s);
	const s = `${subject} ${body.slice(0, 200)}`.trim();
	return /[\p{L}\p{N}]{3,}/u.test(s) ? s.slice(0, 300) : null;
export interface CsatSummary {
	ratings: number;
	avg_rating: string | null;
	csat: string | null;
	rated_tickets_share: string | null;
	r1: number;
	r2: number;
	r3: number;
	r4: number;
	r5: number;
export interface CsatGroup {
	id: string | null;
	name: string;
	ratings: number;
	avg_rating: string | null;
	csat: string | null;
export interface CsatComment {
	ticket_id: string;
	number: number;
	subject: string;
	customer_name: string;
	staff_name: string | null;
	rating: number;
	comment: string;
	rated_at: string;
export interface CsatReport {
	summary: CsatSummary;
	by_department: CsatGroup[];
	by_staff: CsatGroup[];
	comments: CsatComment[];
	const counts = [s.r5, s.r4, s.r3, s.r2, s.r1];
	return counts.map((n, i) => [
		5 - i,
		n,
		s.ratings ? Math.round((100 * n) / s.ratings) : 0,
	]);
	id: string;
	department_id: string | null;
	priority: string | null;
	first_response_minutes: number | null;
	resolution_minutes: number | null;
	warn_percent: number;
	escalate_priority: string | null;
	escalate_to: string | null;
	escalate_department: string | null;
	updated_at: string;
export interface SlaTarget {
	due_at: string;
	state: SlaState;
	policy_id: string | null;
	first_response: SlaTarget | null;
	resolution: SlaTarget | null;
	paused: boolean;
	ticket_id: string;
	number: number;
	subject: string;
	priority: string;
	status: string;
	assigned_to: string | null;
	department_id: string | null;
	fr_due: string | null;
	res_due: string | null;
	state: "warning" | "breached";
	department_id: null,
	priority: null,
	first_response_minutes: 240,
	resolution_minutes: null,
	warn_percent: 80,
	escalate_priority: null,
	escalate_to: null,
	escalate_department: null,
const okMinutes = (m: number | null) =>
	m == null || (Number.isInteger(m) && m >= 1 && m <= MAX_SLA);
	if (d.first_response_minutes == null && d.resolution_minutes == null)
		return false;
	if (!okMinutes(d.first_response_minutes) || !okMinutes(d.resolution_minutes))
		return false;
	if (
		!Number.isInteger(d.warn_percent) ||
		d.warn_percent < 1 ||
		d.warn_percent > 99
	)
		return false;
	if (
		d.first_response_minutes != null &&
		d.resolution_minutes != null &&
		d.resolution_minutes < d.first_response_minutes
	)
		return false;
	return true;
	return v.trim() === "" ? null : Number(v);
export function slaSpecificity(
	p: Pick<SlaPolicy, "department_id" | "priority">,
): number {
	return (p.department_id ? 2 : 0) + (p.priority ? 1 : 0);
export function slaStateVariant(
	s: SlaState,
): "destructive" | "default" | "secondary" | "outline" {
	if (s === "breached" || s === "missed") return "destructive";
	if (s === "warning") return "default";
	return s === "met" ? "secondary" : "outline";
	return Math.round((new Date(due).getTime() - now) / 60_000);
	id: string;
	name: string;
	description: string;
	department_id: string | null;
	reply_body: string;
	reply_internal: boolean;
	set_status: string | null;
	set_priority: string | null;
	assign_mode: AssignMode;
	assign_to: string | null;
	set_department: string | null;
	add_tags: string[];
	is_active: boolean;
	sort_order: number;
	uses: number;
	updated_at: string;
export interface OfferedMacro extends TicketMacro {
	rendered_body: string;
	name: "",
	description: "",
	department_id: null,
	reply_body: "",
	reply_internal: false,
	set_status: null,
	set_priority: null,
	assign_mode: "keep",
	assign_to: null,
	set_department: null,
	add_tags: [],
	is_active: true,
	sort_order: 0,
/** Legacy single-brace placeholders still expanded on insert. */
export const MACRO_PLACEHOLDERS = [
	"customer_name",
	"customer_first_name",
	"customer_email",
	"ticket_number",
	"ticket_subject",
	"department",
	"staff_name",
/** Double-brace placeholders (WHMCS-style), including client_name / service_domain. */
export const MACRO_DOUBLE_BRACE = [
	"client_name",
	"service_domain",
	"customer_name",
	"customer_first_name",
	"customer_email",
	"ticket_number",
	"ticket_subject",
	"department",
	"staff_name",
export interface MacroVariable {
	id: string;
	department_id: string | null;
	key: string;
	label: string;
	value: string;
	is_active: boolean;
	sort_order: number;
	updated_at: string;
export type MacroVariableDraft = Omit<MacroVariable, "id" | "updated_at">;
export const blankMacroVariable: MacroVariableDraft = {
	department_id: null,
	key: "",
	label: "",
	value: "",
	is_active: true,
	sort_order: 0,
const RESERVED_MACRO_VARS = new Set([
	"customer_name",
	"customer_first_name",
	"customer_email",
	"client_name",
	"client_first_name",
	"client_email",
	"ticket_number",
	"ticket_subject",
	"department",
	"staff_name",
	"service_domain",
	"service_product",
]);
/** Mirrors the server key rules for department-scoped macro variables. */
export function macroVariableValid(d: MacroVariableDraft): boolean {
	const key = d.key.trim().toLowerCase();
	if (!/^[a-z][a-z0-9_]{0,63}$/.test(key) || RESERVED_MACRO_VARS.has(key))
		return false;
	if (d.label.length > 100 || d.value.length > 2000) return false;
	return true;
	const name = d.name.trim();
	if (
		!name ||
		name.length > 100 ||
		d.description.length > 500 ||
		d.reply_body.length > 20000
	)
		return false;
	if (d.assign_mode === "user" && !d.assign_to) return false;
	return macroActions(d).length > 0;
export function macroActions(
	d: Pick<
		MacroDraft,
		| "reply_body"
		| "reply_internal"
		| "set_status"
		| "set_priority"
		| "assign_mode"
		| "set_department"
		| "add_tags"
	>,
): string[] {
	const out: string[] = [];
	if (d.reply_body.trim())
		out.push(d.reply_internal ? "macros.do.note" : "macros.do.reply");
	if (d.set_status) out.push("macros.do.status");
	if (d.set_priority) out.push("macros.do.priority");
	if (d.assign_mode !== "keep") out.push(`macros.do.assign_${d.assign_mode}`);
	if (d.set_department) out.push("macros.do.department");
	if (d.add_tags.length) out.push("macros.do.tags");
	return out;
  set_priority: string | null; set_department: string | null; assign_to: string | null; add_tag: string | null; is_active: boolean;
export interface CsatSummary { ratings: number; avg_rating: string | null; csat: string | null; rated_tickets_share: string | null; feedback_requests: number; awaiting_rating: number; r1: number; r2: number; r3: number; r4: number; r5: number }
  sort_order: number; uses: number; updated_at?: string; is_active: boolean;
/** Client-side filter for the searchable canned picker (title, category, body). */
export function filterCannedItems(items: Canned[], query: string): Canned[] {
  const q = query.trim().toLowerCase();
  if (!q) return items;
  return items.filter((c) => {
    const cat = (c.category ?? "").toLowerCase();
    return c.title.toLowerCase().includes(q) || cat.includes(q) || c.body.toLowerCase().includes(q);
  });
