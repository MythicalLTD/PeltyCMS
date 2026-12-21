import { lazy, type ComponentType } from "react";
import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import type { CreateDialogProps, SelectCreate } from "@/components/ui/create";
import { useAllowed } from "@/lib/admin/allowed";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";

type Form = ComponentType<{ creating?: CreateDialogProps }>;
interface Kind { perm: string; label: TranslationKey; keys: string[][]; Form: Form }

// Lazy: these forms open each other (product, currency), and most pages never open one.
const KINDS = {
  customer: { perm: "customers.manage", label: "clients.add", keys: [["admin", "customers"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/clients/CreateClientDialog")).CreateClientDialog })) },
  product: { perm: "catalog.manage", label: "products.add", keys: [["admin", "products"], ["admin", "catalog", "products"], ["catalog"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/catalog/ProductDialog")).ProductDialog })) },
  currency: { perm: "settings.manage", label: "currency.add", keys: [["admin", "currencies"], ["currencies"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/billing/Currencies")).CurrencyDialog })) },
  staff: { perm: "users.manage", label: "staff.add", keys: [["admin", "staff"], ["admin", "roles"], ["admin", "ticket-staff"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/settings/AddStaffDialog")).AddStaffDialog })) },
  legalEntity: { perm: "settings.manage", label: "entity.add", keys: [["admin", "legal-entities"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/billing/LegalEntities")).EntityDialog })) },
  ticketStatus: { perm: "tickets.manage", label: "ticket_statuses.new", keys: [["ticket-statuses"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/support/SupportSettings")).StatusDialog })) },
  cannedReply: { perm: "tickets.manage", label: "support.canned_new", keys: [["admin", "ticket-canned"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/support/SupportSettings")).CannedDialog })) },
  macro: { perm: "tickets.manage", label: "macros.new", keys: [["admin", "ticket-macros"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/support/TicketMacros")).MacroDialog })) },
  gameServer: { perm: "servers.manage", label: "game.servers.add", keys: [["admin", "game-servers"]], Form: lazy(async () => ({ default: (await import("@/pages/admin/gaming/GameServers")).GameServerDialog })) },
} satisfies Record<string, Kind>;

/** Reloads the lists that show the new item before the picker selects it. */
export function reloadFirst(qc: QueryClient, keys: string[][], props: CreateDialogProps): CreateDialogProps {
  return {
    ...props,
    onCreated: async (id, record) => {
      await Promise.all(keys.map((queryKey) => qc.invalidateQueries({ queryKey })));
      await props.onCreated(id, record);
    },
  };
}

/** `create` option that opens the item's full form on top of the picker. Undefined without the permission to add one. */
export function useCreateDialog(kind: keyof typeof KINDS): SelectCreate | undefined {
  const { t } = useI18n();
  const qc = useQueryClient();
  const { perm, label, keys, Form }: Kind = KINDS[kind];
  if (!useAllowed(perm)) return undefined;
  return { label: t(label), dialog: (props) => <Form creating={reloadFirst(qc, keys, props)} /> };
}
