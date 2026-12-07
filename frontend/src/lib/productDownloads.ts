export type ProductDownloadKind = "file" | "link";

export interface ProductDownload {
  id: string;
  product_id: string;
  title: string;
  description: string;
  kind: ProductDownloadKind;
  filename: string | null;
  content_type: string | null;
  size_bytes: number | null;
  url: string | null;
  sort_order: number;
  created_at: string;
}

export const PRODUCT_DOWNLOAD_ACCEPT = ".zip,.gz,.tgz,.pdf,.png,.jpg,.jpeg,.txt";
export const PRODUCT_DOWNLOAD_MAX = 25 * 1024 * 1024;
