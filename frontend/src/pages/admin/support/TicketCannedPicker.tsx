import { useMemo, useState } from "react";
import { ChatTextIcon, CaretUpDownIcon } from "@phosphor-icons/react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/ui/button";
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Textarea } from "@/components/ui/textarea";
import { api } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import { appendCannedBody, cannedByCategory, filterCannedItems, type Canned } from "@/lib/support/support";
import { cn } from "@/lib/utils";

type Preview = { cannedId: string; title: string; body: string };

/** Searchable canned-reply picker with preview/edit before inserting into the composer. */
export function TicketCannedPicker({
  ticketId,
  items,
  onInsert,
  onError,
}: {
  ticketId: string;
  items: Canned[];
  onInsert: (body: string) => void;
  onError: (e: unknown) => void;
}) {
  const { t } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [preview, setPreview] = useState<Preview | null>(null);
  const [draft, setDraft] = useState("");
  const filtered = useMemo(() => filterCannedItems(items, q), [items, q]);
  const groups = useMemo(() => cannedByCategory(filtered), [filtered]);

  const loadPreview = useMutation({
    mutationFn: (cannedId: string) =>
      api<{ title: string; body: string; canned_id: string }>(`/admin/tickets/${ticketId}/canned/${cannedId}/preview`, { method: "POST" }),
    onSuccess: (r, cannedId) => {
      setPreview({ cannedId, title: r.title, body: r.body });
      setDraft(r.body);
      setOpen(false);
      setQ("");
    },
    onError,
  });

  const confirm = useMutation({
    mutationFn: () => api<{ body: string }>(`/admin/tickets/${ticketId}/canned/${preview!.cannedId}/insert`, {
      method: "POST",
      body: { body: draft },
    }),
    onSuccess: (r) => {
      onInsert(r.body);
      setPreview(null);
      void qc.invalidateQueries({ queryKey: ["admin", "ticket-canned"] });
    },
    onError,
  });

  if (!items.length) return null;

  return (
    <>
      <Popover open={open} onOpenChange={(o) => { setOpen(o); if (o) setQ(""); }}>
        <PopoverTrigger asChild>
          <Button type="button" variant="outline" aria-expanded={open} aria-haspopup="listbox" className="h-10 w-full justify-between font-normal sm:w-64">
            <span className="flex min-w-0 items-center gap-2 truncate text-muted-foreground">
              <ChatTextIcon aria-hidden className="size-4 shrink-0" />
              {t("tickets.insert_canned")}
            </span>
            <CaretUpDownIcon className="opacity-50" aria-hidden />
          </Button>
        </PopoverTrigger>
        <PopoverContent className="w-(--radix-popover-trigger-width) p-0 sm:w-80" align="start">
          <Command shouldFilter={false}>
            <CommandInput value={q} onValueChange={setQ} placeholder={t("tickets.canned_search")} />
            <CommandList>
              <CommandEmpty>{t("common.empty")}</CommandEmpty>
              {groups.map((g) => (
                <CommandGroup key={g.key || "__general"} heading={g.key ? g.key : t("tickets.canned_general")}>
                  {g.items.map((c) => (
                    <CommandItem
                      key={c.id}
                      value={c.id}
                      disabled={loadPreview.isPending}
                      onSelect={() => loadPreview.mutate(c.id)}
                      className="flex flex-col items-start gap-0.5 py-2"
                    >
                      <span className="font-medium">{c.title}</span>
                      {c.category?.trim() && <span className="text-xs text-muted-foreground">{c.category}</span>}
                    </CommandItem>
                  ))}
                </CommandGroup>
              ))}
            </CommandList>
          </Command>
        </PopoverContent>
      </Popover>
      <Dialog open={!!preview} onOpenChange={(o) => { if (!o) setPreview(null); }}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader><DialogTitle>{preview?.title}</DialogTitle></DialogHeader>
          <Textarea rows={8} value={draft} onChange={(e) => setDraft(e.target.value)} aria-label={t("tickets.reply")} className={cn(confirm.isPending && "opacity-70")} />
          <DialogFooter>
            <Button variant="outline" onClick={() => setPreview(null)}>{t("common.cancel")}</Button>
            <Button disabled={!draft.trim() || confirm.isPending} onClick={() => confirm.mutate()}>{t("tickets.canned_insert_confirm")}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
