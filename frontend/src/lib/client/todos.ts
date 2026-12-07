/** WHMCS-style client dashboard to-do checklist helpers. */

export const TODO_KINDS = ["unpaid_invoice", "pending_domain", "unverified_email", "ticket_reply"] as const;
export type TodoKind = (typeof TODO_KINDS)[number];

export interface ClientTodo {
  kind: TodoKind;
  id: string | null;
  title: string;
  href: string;
}

export function isTodoKind(v: string): v is TodoKind {
  return (TODO_KINDS as readonly string[]).includes(v);
}

/** Stable list key / dismiss identity for a checklist row. */
export function todoKey(todo: Pick<ClientTodo, "kind" | "id" | "href">): string {
  return `${todo.kind}:${todo.id ?? todo.href}`;
}

/** Drop rows the client already dismissed (optimistic UI / local filter). */
export function withoutDismissed(items: ClientTodo[], dismissed: Iterable<string>): ClientTodo[] {
  const skip = new Set(dismissed);
  return items.filter((t) => !skip.has(todoKey(t)));
}
