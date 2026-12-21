import { useQueryClient } from "@tanstack/react-query";
import { api } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n-core";
import { slugify } from "@/lib/slug";
import type { SelectCreate } from "@/components/ui/create";
import { useAllowed } from "@/lib/admin/allowed";

// Names with no latin letters or digits slugify to nothing, which the server rejects.
const slugOf = (name: string) => slugify(name) || `item-${Date.now().toString(36)}`;

const KINDS = {
  productGroup: { perm: "catalog.manage", path: "/admin/catalog/groups", keys: [["admin", "catalog", "groups"], ["admin", "order-forms"], ["catalog"]], label: "create.product_group", body: (name: string) => ({ name, slug: slugOf(name) }) },
  clientGroup: { perm: "client_groups.manage", path: "/admin/client-groups", keys: [["admin", "client-groups"]], label: "create.client_group", body: (name: string) => ({ name }) },
  kbCategory: { perm: "content.manage", path: "/admin/kb/categories", keys: [["admin", "kb", "categories"]], label: "create.kb_category", body: (name: string) => ({ name, slug: slugOf(name) }) },
  department: { perm: "tickets.manage", path: "/admin/ticket-departments", keys: [["admin", "ticket-departments"], ["admin", "chat-departments"]], label: "create.department", body: (name: string) => ({ name }) },
  serverGroup: { perm: "servers.manage", path: "/admin/server-groups", keys: [["admin", "server-groups"]], label: "create.server_group", body: (name: string) => ({ name }) },
} satisfies Record<string, { perm: string; path: string; keys: string[][]; label: TranslationKey; body: (name: string) => object }>;

/** `create` option for a picker whose items need nothing but a name. Undefined without the permission to add one. */
export function useQuickCreate(kind: keyof typeof KINDS): SelectCreate | undefined {
  const { t } = useI18n();
  const qc = useQueryClient();
  const k = KINDS[kind];
  if (!useAllowed(k.perm)) return undefined;
  return {
    label: t(k.label),
    run: async (name: string) => {
      const { id } = await api<{ id: string }>(k.path, { method: "POST", body: k.body(name) });
      // The new option has to be in the list before it is picked.
      await Promise.all(k.keys.map((queryKey) => qc.invalidateQueries({ queryKey })));
      return id;
    },
  };
}
