import { useQueryClient } from "@tanstack/react-query";
import type { Me } from "@/lib/api";

/** Whether the signed-in staff member holds a permission. True while the account is not loaded: the server decides anyway. */
export function useAllowed(permission: string): boolean {
  const me = useQueryClient().getQueryData<Me | null>(["me"]);
  return !me || me.permissions.includes(permission);
}
