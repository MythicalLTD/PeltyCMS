export interface ClientDocument {
  id: string;
  customer_id: string;
  uploaded_by: string | null;
  title: string;
  description: string;
  filename: string;
  content_type: string;
  size_bytes: number;
  admin_only: boolean;
  scan_status: "skipped" | "clean" | "unscanned";
  created_at: string;
}

/** Session-aware download (cookies); avoids naked links that skip SPA error handling. */
export async function downloadClientDocument(apiPath: string, filename: string): Promise<void> {
  const res = await fetch(`/api/v1${apiPath}`, { credentials: "same-origin", cache: "no-store" });
  if (!res.ok) {
    const data: unknown = await res.json().catch(() => null);
    const code =
      (data as { error?: { code?: string } } | null)?.error?.code ?? "error.internal";
    const { ApiError } = await import("@/lib/api");
    throw new ApiError(res.status, code, res.statusText);
  }
  const blob = await res.blob();
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.rel = "noopener";
  a.click();
  URL.revokeObjectURL(url);
}

export const CLIENT_DOCUMENT_MAX = 25 * 1024 * 1024;
export const CLIENT_DOCUMENT_ACCEPT = ".zip,.gz,.tgz,.pdf,.png,.jpg,.jpeg,.txt";
