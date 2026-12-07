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
  created_at: string;
}

export const CLIENT_DOCUMENT_MAX = 25 * 1024 * 1024;
export const CLIENT_DOCUMENT_ACCEPT = ".zip,.gz,.tgz,.pdf,.png,.jpg,.jpeg,.txt";
