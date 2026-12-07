import { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { PaperPlaneTiltIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { FormError } from "@/components/Field";
import { api, ApiError } from "@/lib/api";
import { enabledSendable, type CustomerEmailTemplate } from "@/lib/admin/adminOps";
import { workspaceKey } from "@/lib/admin/customerWorkspace";
import { useI18n } from "@/lib/i18n";

/** WHMCS SendEmail: queue one enabled template to this client's primary address. */
export function SendCustomerEmail({ customerId, onSent }: { customerId: string; onSent?: () => void }) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const [open, setOpen] = useState(false);
  const [template, setTemplate] = useState("");
  const cat = useQuery({
    queryKey: ["admin", "customer-email-templates"],
    queryFn: () => api<{ items: CustomerEmailTemplate[] }>("/admin/customer-email-templates"),
    enabled: open,
  });
  const items = useMemo(() => enabledSendable(cat.data?.items ?? []), [cat.data]);
  const send = useMutation({
    mutationFn: () => api(`/admin/customers/${customerId}/emails/send`, { method: "POST", body: { template } }),
    onSuccess: () => {
      toast.success(t("ops.email_sent"));
      setOpen(false);
      setTemplate("");
      void qc.invalidateQueries({ queryKey: workspaceKey(customerId) });
      onSent?.();
    },
  });
  const err = send.error instanceof ApiError ? tCode(send.error.code) : send.error ? t("error.internal") : null;
  return (
    <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) { setTemplate(""); send.reset(); } }}>
      <DialogTrigger asChild>
        <Button size="sm" variant="outline"><PaperPlaneTiltIcon aria-hidden />{t("ops.send_email")}</Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t("ops.send_email")}</DialogTitle>
          <DialogDescription>{t("ops.send_email_hint")}</DialogDescription>
        </DialogHeader>
        <div className="grid gap-3">
          <div className="grid gap-2">
            <Label htmlFor="send-tpl">{t("ops.template")}</Label>
            <Select value={template || undefined} onValueChange={setTemplate}>
              <SelectTrigger id="send-tpl" className="w-full"><SelectValue placeholder={t("ops.choose_template")} /></SelectTrigger>
              <SelectContent>
                {items.map((x) => (
                  <SelectItem key={x.name} value={x.name}>{tCode(`email.name.${x.name}`)}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <FormError message={err} />
        </div>
        <DialogFooter>
          <Button disabled={!template || send.isPending} onClick={() => send.mutate()}>{t("ops.send_email_confirm")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
