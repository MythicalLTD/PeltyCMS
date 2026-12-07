import { useState } from "react";
import { useNavigate } from "react-router";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowsMergeIcon, LockIcon, UserSwitchIcon } from "@phosphor-icons/react";
import { toast } from "sonner";
import { ConfirmAction } from "@/components/ConfirmAction";
import { CustomerPicker } from "@/components/admin/CustomerPicker";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { api, ApiError, setCsrfToken } from "@/lib/api";
import { mergePreviewLines, mergeTargetLabel, type MergePreview } from "@/lib/admin/clientMerge";
import { useI18n } from "@/lib/i18n";

/** Admin actions on a client: sign in as client, close account, merge into another client. */
export function ClientAccountActions({ customerId, closed }: { customerId: string; closed?: boolean }) {
  const { t, tCode } = useI18n();
  const qc = useQueryClient();
  const nav = useNavigate();
  const [into, setInto] = useState("");
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const canPreview = open && !!into && into !== customerId;
  const preview = useQuery({
    queryKey: ["admin", "customers", customerId, "merge-preview", into],
    queryFn: () => api<MergePreview>(`/admin/customers/${encodeURIComponent(customerId)}/merge-preview?into=${encodeURIComponent(into)}`),
    enabled: canPreview,
    retry: false,
  });
  const fail = (e: unknown) => toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
  const loginAs = async () => {
    try {
      const r = await api<{ csrf_token: string; redirect: string }>(`/admin/customers/${customerId}/login-as`, { method: "POST" });
      setCsrfToken(r.csrf_token);
      window.location.assign(r.redirect);
    } catch (e) { fail(e); }
  };
  const close = async () => {
    try { await api(`/admin/customers/${customerId}/close`, { method: "POST" }); toast.success(t("client_actions.closed")); void qc.invalidateQueries({ queryKey: ["admin"] }); } catch (e) { fail(e); }
  };
  const merge = async () => {
    setBusy(true);
    try {
      await api(`/admin/customers/${customerId}/merge`, { method: "POST", body: { into } });
      toast.success(t("client_actions.merged"));
      setOpen(false);
      nav(`/admin/customers/${into}`);
    } catch (e) { fail(e); } finally { setBusy(false); }
  };
  const lines = preview.data ? mergePreviewLines(preview.data.moves, t) : [];
  const intoLabel = preview.data ? mergeTargetLabel(preview.data.into) : "";
  const confirmReady = canPreview && !!preview.data && !preview.isError && !busy;
  return (
    <div className="flex flex-wrap gap-2">
      <Button size="sm" variant="outline" onClick={() => void loginAs()} disabled={closed}><UserSwitchIcon />{t("client_actions.login_as")}</Button>
      <Dialog open={open} onOpenChange={(o) => { setOpen(o); if (!o) setInto(""); }}>
        <DialogTrigger asChild><Button size="sm" variant="outline"><ArrowsMergeIcon />{t("client_actions.merge")}</Button></DialogTrigger>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t("client_actions.merge")}</DialogTitle>
            <DialogDescription>{t("client_actions.merge_hint")}</DialogDescription>
          </DialogHeader>
          <CustomerPicker value={into} onChange={setInto} />
          {canPreview && preview.isLoading && <Skeleton className="h-20" />}
          {canPreview && preview.isError && (
            <p role="alert" className="text-sm text-destructive">
              {preview.error instanceof ApiError ? tCode(preview.error.code) : t("error.internal")}
            </p>
          )}
          {preview.data && (
            <div className="grid gap-2 rounded-md border bg-muted/30 p-3 text-sm">
              <p>{t("client_actions.merge_into", { target: intoLabel })}</p>
              {lines.length === 0 ? (
                <p className="text-muted-foreground">{t("client_actions.merge_empty")}</p>
              ) : (
                <>
                  <p className="font-medium">{t("client_actions.merge_moves", { total: preview.data.total })}</p>
                  <ul className="list-disc space-y-1 pl-5 text-muted-foreground">
                    {lines.map((line) => <li key={line}>{line}</li>)}
                  </ul>
                </>
              )}
              <p className="text-muted-foreground">{t("client_actions.merge_unique_note")}</p>
            </div>
          )}
          <DialogFooter>
            <ConfirmAction
              description={t("client_actions.merge_confirm_detail", { target: intoLabel || into })}
              confirmLabel={t("client_actions.merge_confirm")}
              disabled={!confirmReady}
              onConfirm={() => void merge()}
            >
              <Button variant="destructive" disabled={!confirmReady}>{t("client_actions.merge_confirm")}</Button>
            </ConfirmAction>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      {!closed && (
        <ConfirmAction description={t("client_actions.close_hint")} confirmLabel={t("client_actions.close")} onConfirm={() => void close()}>
          <Button size="sm" variant="outline" className="text-destructive hover:text-destructive"><LockIcon />{t("client_actions.close")}</Button>
        </ConfirmAction>
      )}
    </div>
  );
}
import { useQueryClient } from "@tanstack/react-query";
import { ArrowsMergeIcon, KeyIcon, LockIcon, UserSwitchIcon } from "@phosphor-icons/react";
  const forcePassword = async () => {
      await api(`/admin/customers/${customerId}/force-password-change`, { method: "POST" });
      toast.success(t("client_actions.force_password_done"));
        <ConfirmAction description={t("client_actions.force_password_hint")} confirmLabel={t("client_actions.force_password")} onConfirm={() => void forcePassword()}>
          <Button size="sm" variant="outline"><KeyIcon />{t("client_actions.force_password")}</Button>
      <Dialog open={open} onOpenChange={setOpen}>
          <DialogHeader><DialogTitle>{t("client_actions.merge")}</DialogTitle><DialogDescription>{t("client_actions.merge_hint")}</DialogDescription></DialogHeader>
          <DialogFooter><Button variant="destructive" disabled={!into || into === customerId || busy} onClick={() => void merge()}>{t("client_actions.merge_confirm")}</Button></DialogFooter>
import { ArrowsMergeIcon, CheckCircleIcon, LockIcon, UserSwitchIcon } from "@phosphor-icons/react";
import { useMe } from "@/lib/auth";
/** Admin actions on a client: sign in as client, close account, merge into another client, force-verify email. */
export function ClientAccountActions({
  customerId,
  closed,
  ownerUserId,
  emailVerifiedAt,
}: {
  customerId: string;
  closed?: boolean;
  ownerUserId?: string | null;
  emailVerifiedAt?: string | null;
}) {
  const me = useMe();
  const [verifying, setVerifying] = useState(false);
  const canForceVerify = !!ownerUserId && !emailVerifiedAt && (me.data?.permissions ?? []).includes("users.manage");
  const forceVerify = async () => {
    if (!ownerUserId) return;
    setVerifying(true);
      await api(`/admin/users/${ownerUserId}/verify-email`, { method: "POST" });
      toast.success(t("admin.users.marked_verified"));
      void qc.invalidateQueries({ queryKey: ["admin"] });
    } catch (e) { fail(e); } finally { setVerifying(false); }
      {canForceVerify && (
        <Button size="sm" variant="outline" disabled={verifying} onClick={() => void forceVerify()}>
          <CheckCircleIcon />{t("admin.users.mark_verified")}
        </Button>
import {
	ArrowsMergeIcon,
	LockIcon,
	UserSwitchIcon,
} from "@phosphor-icons/react";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
	DialogTrigger,
} from "@/components/ui/dialog";
import { ApiError, api, setCsrfToken } from "@/lib/api";
	customerId,
	closed,
	customerId: string;
	closed?: boolean;
	const { t, tCode } = useI18n();
	const qc = useQueryClient();
	const nav = useNavigate();
	const [into, setInto] = useState("");
	const [open, setOpen] = useState(false);
	const [busy, setBusy] = useState(false);
	const fail = (e: unknown) =>
		toast.error(e instanceof ApiError ? tCode(e.code) : t("error.internal"));
	const loginAs = async () => {
		try {
			const r = await api<{ csrf_token: string; redirect: string }>(
				`/admin/customers/${customerId}/login-as`,
				{ method: "POST" },
			);
			setCsrfToken(r.csrf_token);
			window.location.assign(r.redirect);
		} catch (e) {
			fail(e);
		}
	};
	const close = async () => {
		try {
			await api(`/admin/customers/${customerId}/close`, { method: "POST" });
			toast.success(t("client_actions.closed"));
			void qc.invalidateQueries({ queryKey: ["admin"] });
		} catch (e) {
			fail(e);
		}
	};
	const merge = async () => {
		setBusy(true);
		try {
			await api(`/admin/customers/${customerId}/merge`, {
				method: "POST",
				body: { into },
			});
			toast.success(t("client_actions.merged"));
			setOpen(false);
			nav(`/admin/customers/${into}`);
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	return (
		<div className="flex flex-wrap gap-2">
			<Button
				size="sm"
				variant="outline"
				onClick={() => void loginAs()}
				disabled={closed}
			>
				<UserSwitchIcon />
				{t("client_actions.login_as")}
			</Button>
			<Dialog
				open={open}
				onOpenChange={(next) => {
					setOpen(next);
					if (!next) setInto("");
				}}
			>
				<DialogTrigger asChild>
					<Button size="sm" variant="outline" disabled={closed}>
						<ArrowsMergeIcon />
						{t("client_actions.merge")}
					</Button>
				</DialogTrigger>
				<DialogContent>
					<DialogHeader>
						<DialogTitle>{t("client_actions.merge")}</DialogTitle>
						<DialogDescription>
							{t("client_actions.merge_hint")}
						</DialogDescription>
					</DialogHeader>
					<CustomerPicker
						value={into}
						onChange={setInto}
						excludeId={customerId}
					/>
					<p className="text-sm text-muted-foreground">
						{t("client_actions.merge_detail")}
					</p>
					<DialogFooter>
						<ConfirmAction
							description={t("client_actions.merge_confirm_detail")}
							confirmLabel={t("client_actions.merge_confirm")}
							disabled={!into || into === customerId || busy}
							onConfirm={() => void merge()}
						>
							<Button
								variant="destructive"
								disabled={!into || into === customerId || busy}
							>
								{t("client_actions.merge_confirm")}
							</Button>
						</ConfirmAction>
					</DialogFooter>
				</DialogContent>
			</Dialog>
			{!closed && (
				<ConfirmAction
					description={t("client_actions.close_hint")}
					confirmLabel={t("client_actions.close")}
					onConfirm={() => void close()}
				>
					<Button
						size="sm"
						variant="outline"
						className="text-destructive hover:text-destructive"
					>
						<LockIcon />
						{t("client_actions.close")}
					</Button>
				</ConfirmAction>
			)}
		</div>
	);
      <ConfirmAction
        destructive={false}
        description={t("client_actions.login_as_hint")}
        confirmLabel={t("client_actions.login_as")}
        onConfirm={() => void loginAs()}
        disabled={closed}
      >
        <Button size="sm" variant="outline" data-testid="login-as-client" disabled={closed}>
          <UserSwitchIcon />{t("client_actions.login_as")}
      </ConfirmAction>
import { ArrowsMergeIcon, EnvelopeIcon, LockIcon, UserSwitchIcon } from "@phosphor-icons/react";
  const sendReset = async () => {
      await api(`/admin/customers/${customerId}/send-password-reset`, { method: "POST" });
      toast.success(t("client_actions.send_reset_done"));
        <ConfirmAction description={t("client_actions.send_reset_hint")} confirmLabel={t("client_actions.send_reset")} destructive={false} onConfirm={() => void sendReset()}>
          <Button size="sm" variant="outline"><EnvelopeIcon />{t("client_actions.send_reset")}</Button>
