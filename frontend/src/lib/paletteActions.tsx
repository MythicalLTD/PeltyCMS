import { lazy, type ReactNode } from "react";
import { useNavigate } from "react-router";
import { BuildingsIcon, FileTextIcon, LifebuoyIcon, PackageIcon, SignOutIcon, UserGearIcon, type Icon } from "@phosphor-icons/react";
import { CreateDialogHost } from "@/components/ui/create";
import { useAllowed } from "@/lib/admin/allowed";
import { useCreateDialog } from "@/lib/admin/createDialog";
import { useAuthActions } from "@/lib/auth";
import { pathAllowed, useClientAccess } from "@/lib/clientAccess";
import { useI18n } from "@/lib/i18n";
import type { NavScope } from "@/lib/navRegistry";
import { CreateInvoiceDialog } from "@/pages/admin/billing/BillableItems";

const OpenTicketDialog = lazy(() => import("@/pages/admin/support/OpenTicketDialog").then((m) => ({ default: m.OpenTicketDialog })));

export interface PaletteAction {
  id: string;
  label: string;
  icon: Icon;
  /** More words that find this action. */
  words?: string;
  /** Record type it adds. `dialog` can then start from what was typed. */
  creates?: string;
  /** Left out of the list shown before anything is typed. */
  searchOnly?: boolean;
  run?: () => void;
  dialog?: (name: string, onClose: () => void) => ReactNode;
}

/** Things the search dialog can do besides opening a page, limited to what this user may do. */
export function usePaletteActions(scope: NavScope): PaletteAction[] {
  const { t } = useI18n();
  const nav = useNavigate();
  const { logout } = useAuthActions();
  const admin = scope === "admin";
  const client = useCreateDialog("customer");
  const product = useCreateDialog("product");
  const staff = useCreateDialog("staff");
  const invoices = useAllowed("invoices.manage");
  const tickets = useAllowed("tickets.manage");
  const access = useClientAccess(!admin);
  const words = t("search.create_words");
  const signOut: PaletteAction = { id: "sign-out", label: t("nav.logout"), icon: SignOutIcon, searchOnly: true, run: () => { void logout().then(() => nav("/login")); } };

  if (!admin) {
    const open: PaletteAction = { id: "ticket", label: t("tickets.new"), icon: LifebuoyIcon, words, run: () => { void nav("/tickets?new=1"); } };
    return [...(pathAllowed("/tickets", access.data) ? [open] : []), signOut];
  }
  const form = (id: string, icon: Icon, create: typeof client, creates: string | undefined, href: (id: string) => string): PaletteAction[] =>
    create ? [{
      id, icon, words, creates, label: create.label,
      dialog: (name, onClose) => (
        <CreateDialogHost create={create} name={name} onClose={onClose} onCreated={async (newId) => { onClose(); void nav(href(newId)); }} />
      ),
    }] : [];
  return [
    ...form("client", BuildingsIcon, client, "customers", (id) => `/admin/customers/${id}`),
    ...(invoices ? [{ id: "invoice", label: t("billable.create_invoice"), icon: FileTextIcon, words, dialog: (_: string, onClose: () => void) => <CreateInvoiceDialog onClose={onClose} /> }] : []),
    ...(tickets ? [{ id: "ticket", label: t("tickets.new"), icon: LifebuoyIcon, words, dialog: (_: string, onClose: () => void) => <OpenTicketDialog onClose={onClose} /> }] : []),
    ...form("product", PackageIcon, product, "products", () => "/admin/products"),
    ...form("staff", UserGearIcon, staff, undefined, () => "/admin/staff"),
    signOut,
  ];
}
