import { ClientDocumentsPanel } from "@/components/clients/ClientDocumentsPanel";
import { PageHeader } from "@/components/PageHeader";
import { useI18n } from "@/lib/i18n";

export function ClientDocumentsPage() {
  const { t } = useI18n();
  return (
    <div className="flex min-w-0 flex-col gap-6">
      <PageHeader title={t("client_documents.title")} description={t("client_documents.hint")} />
      <ClientDocumentsPanel />
    </div>
  );
}
