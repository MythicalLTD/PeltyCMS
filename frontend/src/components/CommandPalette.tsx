import { Suspense, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useNavigate } from "react-router";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { BookOpenTextIcon, BuildingsIcon, CircleNotchIcon, ClockCounterClockwiseIcon, FileTextIcon, GlobeIcon, HardDrivesIcon, KanbanIcon, LifebuoyIcon, MagnifyingGlassIcon, NotePencilIcon, PackageIcon, PlusIcon, PuzzlePieceIcon, ShoppingCartIcon, XIcon, type Icon } from "@phosphor-icons/react";
import { UserAvatar } from "@/components/account/UserAvatar";
import { TicketStatusBadge } from "@/components/support/TicketStatuses";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Command, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { ICONS } from "@/components/plugin-ui/icons";
import { usePluginPages, pluginPagePath } from "@/lib/addons/plugins";
import { searchable } from "@/lib/admin/adminTools";
import { api } from "@/lib/api";
import { useMe } from "@/lib/auth";
import { statusTone } from "@/lib/billing/billing";
import { pathAllowed, useClientAccess } from "@/lib/clientAccess";
import { useI18n } from "@/lib/i18n";
import { routeAllowed, useModules } from "@/lib/modules";
import { flatNav, type NavScope } from "@/lib/navRegistry";
import { clearRecents, hitHref, hitStatus, hitText, matchActions, matchPages, pushRecent, readRecents, resultGroups, splitMatch, suggestedPages, type Hit, type Recent } from "@/lib/palette";
import { usePaletteActions, type PaletteAction } from "@/lib/paletteActions";
import { cn, toneVariant } from "@/lib/utils";

const KIND_ICONS: Record<string, Icon> = {
  customers: BuildingsIcon, invoices: FileTextIcon, services: HardDrivesIcon, tickets: LifebuoyIcon, domains: GlobeIcon,
  orders: ShoppingCartIcon, products: PackageIcon, quotes: NotePencilIcon, projects: KanbanIcon, kb: BookOpenTextIcon,
};
const MOD = /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘" : "Ctrl";

const Key = ({ children }: { children: ReactNode }) => <kbd className="rounded border bg-muted px-1.5 py-0.5 font-sans text-xs text-muted-foreground">{children}</kbd>;

/** Text with the part that matched the search in bold. */
function Match({ text, q }: { text: string; q: string }) {
  const parts = splitMatch(text, q);
  if (!parts) return text;
  return <>{parts[0]}<mark className="bg-transparent font-semibold text-primary">{parts[1]}</mark>{parts[2]}</>;
}

function Row({ value, icon, title, detail, end, q = "", onSelect }: {
  value: string; icon: ReactNode; title: string; detail?: string; end?: ReactNode; q?: string; onSelect: () => void;
}) {
  return (
    <CommandItem value={value} onSelect={onSelect} className="min-h-11 gap-3 rounded-md px-2.5 py-2">
      <span className="grid size-8 shrink-0 place-items-center" aria-hidden>{icon}</span>
      <span className="grid min-w-0 flex-1 leading-tight">
        <span className="truncate"><Match text={title} q={q} /></span>
        {detail && <span className="truncate text-xs text-muted-foreground"><Match text={detail} q={q} /></span>}
      </span>
      {end}
    </CommandItem>
  );
}

function HitIcon({ kind, hit }: { kind: string; hit: Hit }) {
  if (kind === "customers") {
    return <UserAvatar size="sm" className="size-8" userId={hit.owner_user_id as string | null} version={hit.owner_avatar_version as number | null} name={String(hit.name || hit.organization || "")} email={String(hit.email)} />;
  }
  const I = KIND_ICONS[kind] ?? FileTextIcon;
  return <I className="size-5" />;
}

function HitStatus({ kind, status }: { kind: string; status: unknown }) {
  const { tCode } = useI18n();
  if (typeof status !== "string") return null;
  if (kind === "tickets") return <TicketStatusBadge status={status} />;
  return <Badge variant={toneVariant(statusTone(status))}>{tCode(hitStatus(kind, status))}</Badge>;
}

const ActionDialog = ({ action, name, onClose }: { action: PaletteAction; name: string; onClose: () => void }) => action.dialog?.(name, onClose);

/** Ctrl/⌘+K search over pages, records and actions. */
export function CommandPalette({ scope }: { scope: NavScope }) {
  const { t, tCode, lang } = useI18n();
  const nav = useNavigate();
  const { data: me } = useMe();
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [kind, setKind] = useState<string | null>(null);
  const [debounced, setDebounced] = useState("");
  const [recents, setRecents] = useState<Recent[]>([]);
  const [dialog, setDialog] = useState<{ action: PaletteAction; name: string } | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const newTab = useRef(false);
  const byKey = useRef(false);
  useEffect(() => {
    const id = setTimeout(() => setDebounced(q.trim()), 200);
    return () => clearTimeout(id);
  }, [q]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() === "k" && (e.metaKey || e.ctrlKey)) { e.preventDefault(); setOpen((o) => !o); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const [gate, setGate] = useState({ open, scope });
  if (open !== gate.open || scope !== gate.scope) {
    setGate({ open, scope });
    if (open) setRecents(readRecents(scope));
    else { setQ(""); setKind(null); }
  }
  const { pages: extPages } = usePluginPages(scope);
  const access = useClientAccess(scope === "client");
  const { enabled: modules } = useModules();
  const actions = usePaletteActions(scope);
  const pages = useMemo(
    () => [
      ...flatNav(scope)
        .filter((p) => (scope !== "client" || pathAllowed(p.to, access.data)) && routeAllowed(p.to, modules))
        .map((p) => ({ ...p, title: t(p.label), group: t(p.category.label), hint: t(p.desc) })),
      // Plugin and WASM addon pages (declarative UI) are searchable too.
      ...extPages.map((p) => ({ to: pluginPagePath(p), primary: false, icon: ICONS[p.icon ?? ""] ?? PuzzlePieceIcon, title: tCode(p.title), group: t("nav.plugins"), hint: p.plugin })),
    ],
    [scope, t, tCode, extPages, access.data, modules],
  );
  // Record search covers the whole account, so people with partial access to one only get pages.
  const kinds = scope === "client" && access.data && !access.data.owner ? [] : resultGroups(scope, me?.permissions);
  const term = q.trim();
  // A picked type lists its newest records before anything is typed.
  const remote = kinds.length > 0 && (kind ? term.length <= 100 : searchable(term));
  const r = useQuery({
    queryKey: [scope, "palette-search", kind, debounced],
    queryFn: () => api<Record<string, Hit[]>>(`/${scope}/search?q=${encodeURIComponent(debounced)}${kind ? `&type=${kind}` : ""}`),
    enabled: open && remote && (kind ? debounced.length <= 100 : searchable(debounced)),
    placeholderData: keepPreviousData,
    staleTime: 30_000,
    meta: { persist: false },
  });
  // Rows still on screen from the previous search.
  const stale = debounced !== term || r.isPlaceholderData;
  const failed = remote && !stale && r.isError;
  const loading = remote && !failed && (stale || r.isPending);
  const results = remote && !failed && r.data ? kinds.filter((g) => !kind || g === kind).map((g) => ({ g, hits: r.data[g] ?? [] })).filter((x) => x.hits.length > 0) : [];
  const firstLoad = loading && results.length === 0;

  const foundPages = kind ? [] : matchPages(pages, q, results.length > 0 ? 4 : 8);
  const foundActions = kind ? [] : matchActions(actions, q).filter((a) => term || !a.searchOnly);
  const suggested = term || kind ? [] : suggestedPages(pages, recents.map((x) => x.href));
  // Nothing of that type matched: offer to add it under the typed name.
  const missing = kind ?? "customers";
  const offer = term.length >= 2 && remote && !loading && !failed && !results.some((x) => x.g === missing)
    ? actions.find((a) => a.creates === missing && !foundActions.includes(a)) : undefined;
  const nothing = (term || kind) && !loading && !failed && results.length + foundPages.length + foundActions.length === 0;

  const go = (rec: Recent) => {
    setRecents(pushRecent(scope, rec));
    if (newTab.current) { window.open(rec.href, "_blank", "noopener"); return; }
    setOpen(false);
    void nav(rec.href);
  };
  const act = (action: PaletteAction, name = "") => {
    setOpen(false);
    if (action.dialog) setDialog({ action, name });
    else action.run?.();
  };
  // Delayed: until it is gone, the dialog pulls focus back into itself.
  const closeDialog = () => { setDialog(null); setTimeout(() => trigger.current?.focus()); };
  const pick = (k: string | null) => { setKind(k); input.current?.focus(); };

  const actionRows = foundActions.length > 0 && (
    <CommandGroup heading={t("search.group.actions")}>
      {foundActions.map((a) => <Row key={a.id} value={`action:${a.id}`} icon={<a.icon className="size-5" />} title={a.label} q={q} onSelect={() => act(a)} />)}
    </CommandGroup>
  );
  return (
    <>
      <Button ref={trigger} variant="outline" size="sm" className="h-11 gap-2 text-muted-foreground md:h-8 lg:w-56 lg:justify-start" onClick={() => setOpen(true)} aria-label={t("search.open")} data-testid="palette-open">
        <MagnifyingGlassIcon />
        <span className="hidden lg:inline">{t("search.open")}</span>
        <span className="ml-auto hidden lg:inline"><Key>{MOD} K</Key></span>
      </Button>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent
          showCloseButton={false}
          className="gap-0 overflow-hidden p-0 max-sm:inset-0 max-sm:h-dvh max-sm:max-w-none max-sm:translate-none max-sm:rounded-none max-sm:border-0 sm:top-[12vh] sm:max-w-3xl sm:translate-y-0"
          onKeyDownCapture={(e) => { newTab.current = e.ctrlKey || e.metaKey; byKey.current = true; }}
          onClickCapture={(e) => { newTab.current = e.ctrlKey || e.metaKey; byKey.current = false; }}
        >
          <DialogTitle className="sr-only">{t("search.open")}</DialogTitle>
          <DialogDescription className="sr-only">{t("search.kbd_hint")}</DialogDescription>
          <Command shouldFilter={false} loop className="min-h-0 bg-transparent">
            <div className="relative shrink-0 [&_[data-slot=command-input-wrapper]]:h-14 [&_[data-slot=command-input-wrapper]]:pr-14 [&_[data-slot=command-input-wrapper]]:pl-4">
              <CommandInput
                ref={input} value={q} onValueChange={setQ} maxLength={100} className="h-14 text-base"
                placeholder={t(scope === "admin" ? "search.placeholder" : "search.client_placeholder")}
                onKeyDown={(e) => { if (e.key === "Backspace" && !q && kind) setKind(null); }}
              />
              {loading && <CircleNotchIcon className="absolute top-1/2 right-14 size-4 -translate-y-1/2 animate-spin text-muted-foreground motion-reduce:hidden" aria-hidden />}
              <DialogClose asChild>
                <Button variant="ghost" size="icon" className="absolute top-1.5 right-1.5 size-11" aria-label={t("common.close")}><XIcon aria-hidden /></Button>
              </DialogClose>
            </div>
            {kinds.length > 0 && (
              <fieldset aria-label={t("search.filter")} className="flex min-w-0 shrink-0 gap-1.5 overflow-x-auto border-b sm:flex-wrap px-3 py-2 [scrollbar-width:none]">
                {[null, ...kinds].map((k) => (
                  <button
                    key={k ?? "all"} type="button" aria-pressed={kind === k} onClick={() => pick(k)}
                    // Enter would reach the list and open its first row instead of pressing this button.
                    onKeyDown={(e) => { if (e.key === "Enter") e.stopPropagation(); }}
                    className={cn(
                      "shrink-0 rounded-md border px-2.5 py-1 text-xs whitespace-nowrap outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 pointer-coarse:min-h-11 pointer-coarse:px-3.5",
                      kind === k ? "border-primary bg-primary/10 font-medium text-foreground" : "text-muted-foreground hover:bg-accent hover:text-accent-foreground",
                    )}
                  >
                    {k ? tCode(`search.group.${k}`) : t("common.all")}
                  </button>
                ))}
              </fieldset>
            )}
            <CommandList className="max-h-none min-h-0 flex-1 sm:h-[min(28rem,55vh)] sm:flex-none">
              {!term && !kind && recents.length > 0 && (
                <CommandGroup heading={t("search.group.recent")}>
                  {recents.map((x) => {
                    const I = (x.kind && KIND_ICONS[x.kind]) || pages.find((p) => p.to === x.href)?.icon || ClockCounterClockwiseIcon;
                    return <Row key={x.href} value={`recent:${x.href}`} icon={<I className="size-5" />} title={x.title} end={x.kind && <span className="text-xs text-muted-foreground">{tCode(`search.group.${x.kind}`)}</span>} onSelect={() => go(x)} />;
                  })}
                  <Row value="clear-recent" icon={<XIcon className="size-4" />} title={t("search.clear_recent")} onSelect={() => { clearRecents(scope); setRecents([]); }} />
                </CommandGroup>
              )}
              {!term && actionRows}
              {suggested.length > 0 && (
                <CommandGroup heading={t("search.group.suggested")}>
                  {suggested.map((p) => <Row key={p.to} value={`suggest:${p.to}`} icon={<p.icon className="size-5" />} title={p.title} detail={p.hint} onSelect={() => go({ href: p.to, title: p.title })} />)}
                </CommandGroup>
              )}
              {foundPages.length > 0 && (
                <CommandGroup heading={t("search.group.pages")}>
                  {foundPages.map((p) => <Row key={p.to} value={`page:${p.to}`} icon={<p.icon className="size-5" />} title={p.title} detail={p.hint} q={q} end={<span className="hidden shrink-0 text-xs text-muted-foreground sm:inline">{p.group}</span>} onSelect={() => go({ href: p.to, title: p.title })} />)}
                </CommandGroup>
              )}
              {term && actionRows}
              {firstLoad && (
                <output className="grid gap-3 p-3" aria-live="polite" data-testid="palette-searching">
                  <span className="sr-only">{t("search.searching")}</span>
                  <Skeleton className="h-9 w-full" /><Skeleton className="h-9 w-full" /><Skeleton className="h-9 w-full" />
                </output>
              )}
              {results.map(({ g, hits }) => (
                <CommandGroup key={g} heading={tCode(`search.group.${g}`)} className={stale ? "opacity-60" : undefined}>
                  {hits.map((h) => {
                    const { title, detail } = hitText(g, h, t, lang);
                    return (
                      <Row
                        key={h.id} value={`${g}:${h.id}`} icon={<HitIcon kind={g} hit={h} />} title={title} detail={detail} q={q} end={<HitStatus kind={g} status={h.status} />}
                        // Enter right after typing must not open a row of the previous search. A clicked row was seen.
                        onSelect={() => { if (!stale || !byKey.current) go({ href: hitHref(scope, g, h), title, kind: g }); }}
                      />
                    );
                  })}
                </CommandGroup>
              ))}
              {failed && (
                <div role="alert" className="flex flex-wrap items-center justify-center gap-3 p-6 text-sm">
                  {t("search.failed")}
                  <Button size="sm" variant="outline" className="pointer-coarse:min-h-11" onKeyDown={(e) => e.stopPropagation()} onClick={() => void r.refetch()}>{t("common.retry")}</Button>
                </div>
              )}
              {nothing && <output className="block px-4 pt-8 pb-4 text-center text-sm text-muted-foreground">{t("search.none")}</output>}
              {offer && (
                <CommandGroup>
                  <Row value={`offer:${offer.id}`} icon={<PlusIcon className="size-5" />} title={`${offer.label}: ${term}`} onSelect={() => act(offer, term)} />
                </CommandGroup>
              )}
            </CommandList>
            <div className="flex shrink-0 items-center gap-4 border-t px-4 py-2 text-xs text-muted-foreground max-sm:hidden pointer-coarse:hidden" aria-hidden>
              <span className="flex items-center gap-1.5"><Key>↑</Key><Key>↓</Key>{t("search.hint_move")}</span>
              <span className="flex items-center gap-1.5"><Key>Enter</Key>{t("common.open")}</span>
              <span className="flex items-center gap-1.5"><Key>{MOD} Enter</Key>{t("search.hint_tab")}</span>
              <span className="ml-auto flex items-center gap-1.5"><Key>Esc</Key>{t("common.close")}</span>
            </div>
          </Command>
        </DialogContent>
      </Dialog>
      {dialog && <Suspense fallback={null}><ActionDialog {...dialog} onClose={closeDialog} /></Suspense>}
    </>
  );
}
