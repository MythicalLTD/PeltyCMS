import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";

export interface SslProduct {
  service_id: string;
  customer_id: string;
  customer_email?: string;
  product_name: string;
  domain: string;
  valid_until: string;
  status: string;
  auto_renew_ok: boolean;
  last_renew_ok?: boolean | null;
  last_renew_error?: string;
}

export function sslProductVariant(status: string): "default" | "secondary" | "destructive" | "outline" {
  if (status === "valid") return "default";
  if (status === "expiring") return "secondary";
  if (status === "expired") return "destructive";
  return "outline";
}

export function useClientSslProducts() {
  const q = useQuery({
    queryKey: ["client", "ssl", "products"],
    queryFn: () => api<{ items: SslProduct[] }>("/client/ssl/products"),
  });
  return new Map((q.data?.items ?? []).map((p) => [p.service_id, p]));
}