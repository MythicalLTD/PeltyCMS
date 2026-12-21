import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { CaretUpDownIcon, CheckIcon, PlusIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "@/components/ui/command";
import { CreateDialogHost } from "@/components/ui/create";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { api, type Paged } from "@/lib/api";
import { useCreateDialog } from "@/lib/admin/createDialog";
import type { Customer } from "@/lib/billing/billing";
import { useI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";

export function customerLabel(c: Pick<Customer, "email" | "organization" | "first_name" | "last_name">): string {
  const name = c.organization?.trim() || `${c.first_name ?? ""} ${c.last_name ?? ""}`.trim();
  return name ? `${name} · ${c.email}` : c.email;
}

/** Async customer combobox: searches /admin/customers server-side (debounced). `existingOnly` hides "Add client". */
export function CustomerPicker({
  value,
  onChange,
  placeholder,
  existingOnly = false,
}: {
  value: string;
  onChange: (id: string, customer?: Customer) => void;
  placeholder?: string;
  existingOnly?: boolean;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [dq, setDq] = useState("");
  const addClient = useCreateDialog("customer");
  const create = existingOnly ? undefined : addClient;
  const [creating, setCreating] = useState<string | null>(null);
  const pick = (c: Customer) => { onChange(c.id, c); setPicked(c); setOpen(false); };
  const [picked, setPicked] = useState<Customer | null>(null);
  useEffect(() => { const h = setTimeout(() => setDq(q.trim()), 200); return () => clearTimeout(h); }, [q]);
  const [seenValue, setSeenValue] = useState(value);
  if (value !== seenValue) {
    setSeenValue(value);
    setPicked((p) => (!value ? null : p && p.id !== value ? null : p));
  }
  const { data, isFetching } = useQuery({
    queryKey: ["admin", "customers", "picker", dq],
    queryFn: () => api<Paged<Customer>>(`/admin/customers?per_page=25${dq ? `&q=${encodeURIComponent(dq)}` : ""}`),
    enabled: open,
  });
  const needResolve = !!value && (!picked || picked.id !== value);
  const resolve = useQuery({
    queryKey: ["admin", "customers", "picker", "one", value],
    queryFn: () => api<{ customer: Customer }>(`/admin/customers/${encodeURIComponent(value)}`),
    enabled: needResolve,
  });
  const [seenResolve, setSeenResolve] = useState(resolve.data);
  if (resolve.data !== seenResolve) {
    setSeenResolve(resolve.data);
    if (resolve.data?.customer) setPicked(resolve.data.customer);
  }

  const hint = placeholder ?? t("quotes.pick_customer");
  const shown = picked && picked.id === value ? customerLabel(picked) : value ? (resolve.isFetching ? t("common.loading") : value.slice(0, 8)) : hint;

  return (
    <>
    {/* Modal, so the list scrolls when the picker sits in a dialog. */}
    <Popover modal open={open} onOpenChange={(o) => { setOpen(o); if (o) setQ(""); }}>
      <PopoverTrigger asChild>
        <Button type="button" variant="outline" aria-expanded={open} aria-haspopup="listbox" className="h-10 w-full justify-between font-normal">
          <span className={cn("truncate", !value && "text-muted-foreground")}>{shown}</span>
          <CaretUpDownIcon className="opacity-50" aria-hidden />
        </Button>
      </PopoverTrigger>
      <PopoverContent className="w-(--radix-popover-trigger-width) p-0" align="start">
        <Command shouldFilter={false}>
          <CommandInput value={q} onValueChange={setQ} placeholder={hint} />
          <CommandList className="max-h-[min(18rem,calc(var(--radix-popover-content-available-height)-6rem))]">
            {isFetching && <div className="px-3 py-6 text-center text-sm text-muted-foreground">{t("common.loading")}</div>}
            {!isFetching && <CommandEmpty>{t("common.empty")}</CommandEmpty>}
            {!isFetching && (
              <CommandGroup>
                {(data?.items ?? []).map((c) => (
                  <CommandItem
                    key={c.id}
                    value={c.id}
                    onSelect={() => pick(c)}
                    className="flex flex-col items-start gap-0.5 py-2"
                  >
                    <span className="flex w-full items-center gap-2">
                      <span className="min-w-0 flex-1 truncate font-medium">{c.organization?.trim() || `${c.first_name} ${c.last_name}`.trim() || c.email}</span>
                      <CheckIcon className={cn("size-4 shrink-0", value === c.id ? "opacity-100" : "opacity-0")} aria-hidden />
                    </span>
                    {(c.organization || c.first_name || c.last_name) && (
                      <span className="truncate text-xs text-muted-foreground">{c.email}</span>
                    )}
                  </CommandItem>
                ))}
              </CommandGroup>
            )}
          </CommandList>
        </Command>
        {create && (
          <div className="border-t p-1">
            <Button type="button" variant="ghost" size="sm" className="w-full justify-start px-2 font-normal pointer-coarse:min-h-11" onClick={() => { setCreating(q.trim()); setOpen(false); }}>
              <PlusIcon aria-hidden />{create.label}
            </Button>
          </div>
        )}
      </PopoverContent>
    </Popover>
    {create && creating !== null && (
      <CreateDialogHost create={create} name={creating} onClose={() => setCreating(null)} onCreated={async (_id, record) => { setCreating(null); pick(record as Customer); }} />
    )}
    </>
  );
}
