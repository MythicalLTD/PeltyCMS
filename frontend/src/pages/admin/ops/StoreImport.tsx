import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { CheckCircleIcon, EyeIcon, FileArrowUpIcon, InfoIcon, KeyIcon, StorefrontIcon, UploadSimpleIcon, WarningIcon } from "@phosphor-icons/react";
import { PageHeader } from "@/components/PageHeader";
import { FormError } from "@/components/Field";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { api, ApiError } from "@/lib/api";
import { canSubmit, EMPTY_FORM, FOUND_KEYS, isKnownEntity, orderedEntities, requestBody, STORE_SOURCES, totals, type StoreForm, type StoreMode, type StoreResult, type StoreSource } from "@/lib/admin/storeImport";
import { cn } from "@/lib/utils";
import { useI18n } from "@/lib/i18n";

/** Flat source picker: bordered tiles, no shadows or glows. */
function SourceTile({ active, title, hint, onClick }: { active: boolean; title: string; hint: string; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={cn(
        "flex items-start gap-3 rounded-md border p-4 text-left transition-colors",
        active ? "border-primary bg-primary/5" : "border-border hover:bg-muted/50",
      )}
    >
      <StorefrontIcon className={cn("mt-0.5 size-5 shrink-0", active ? "text-primary" : "text-muted-foreground")} aria-hidden />
      <span className="grid gap-0.5">
        <span className="font-medium">{title}</span>
        <span className="text-sm text-muted-foreground">{hint}</span>
      </span>
    </button>
  );
}

export function AdminStoreImportPage() {
  const { t, tCode } = useI18n();
  const [form, setForm] = useState<StoreForm>(EMPTY_FORM);
  const [fileName, setFileName] = useState("");
  const [result, setResult] = useState<StoreResult | null>(null);
  const err = (e: unknown) => (e ? (e instanceof ApiError ? tCode(e.code) : t("error.internal")) : null);

  const preview = useMutation({
    mutationFn: () => api<StoreResult>("/admin/import/store/preview", { method: "POST", body: requestBody(form) }),
    onSuccess: setResult,
  });
  const run = useMutation({
    mutationFn: () => api<StoreResult>("/admin/import/store/run", { method: "POST", body: requestBody(form) }),
    onSuccess: setResult,
  });
  const busy = preview.isPending || run.isPending;

  /** Any change invalidates the preview: Import needs a fresh one. */
  const update = (patch: Partial<StoreForm>) => {
    setForm((f) => ({ ...f, ...patch }));
    setResult(null);
    preview.reset();
    run.reset();
  };
  const onFile = async (f: File | undefined) => {
    if (!f) return;
    update({ json: await f.text() });
    setFileName(f.name);
  };

  const committed = result ? !result.report.dry_run : false;
  const rows = result ? orderedEntities(result.report.entities) : [];
  const sum = result ? totals(result.report.entities) : null;
  const label = (k: string) => (isKnownEntity(k) ? t(`storeimp.entity.${k}`) : k);

  return (
    <div className="flex w-full flex-col gap-6">
      <PageHeader title={t("storeimp.title")} description={t("storeimp.subtitle")} />

      <Card>
        <CardHeader><CardTitle>{t("storeimp.step_source")}</CardTitle><CardDescription>{t("storeimp.source_hint")}</CardDescription></CardHeader>
        <CardContent className="grid gap-3 sm:grid-cols-2">
          {STORE_SOURCES.map((s: StoreSource) => (
            <SourceTile key={s} active={form.source === s} title={t(`storeimp.source.${s}`)} hint={t(`storeimp.source.${s}_hint`)} onClick={() => update({ source: s })} />
          ))}
        </CardContent>
      </Card>

      <Card>
        <CardHeader><CardTitle>{t("storeimp.step_connect")}</CardTitle><CardDescription>{t("storeimp.connect_hint")}</CardDescription></CardHeader>
        <CardContent className="grid gap-5">
          <Tabs value={form.mode} onValueChange={(v) => update({ mode: v as StoreMode })}>
            <TabsList>
              <TabsTrigger value="api"><KeyIcon aria-hidden />{t("storeimp.mode_api")}</TabsTrigger>
              <TabsTrigger value="file"><FileArrowUpIcon aria-hidden />{t("storeimp.mode_file")}</TabsTrigger>
            </TabsList>
          </Tabs>

          {form.mode === "api" && form.source === "tebex" && (
            <div className="grid gap-4 sm:grid-cols-2">
              <div className="grid gap-1.5">
                <Label htmlFor="tbx-public">{t("storeimp.tebex_public")}</Label>
                <Input id="tbx-public" autoComplete="off" spellCheck={false} value={form.publicToken} onChange={(e) => update({ publicToken: e.target.value })} />
                <p className="text-xs text-muted-foreground">{t("storeimp.tebex_public_hint")}</p>
              </div>
              <div className="grid gap-1.5">
                <Label htmlFor="tbx-secret">{t("storeimp.tebex_secret")}</Label>
                <Input id="tbx-secret" type="password" autoComplete="off" spellCheck={false} value={form.secret} onChange={(e) => update({ secret: e.target.value })} />
                <p className="text-xs text-muted-foreground">{t("storeimp.tebex_secret_hint")}</p>
              </div>
            </div>
          )}
          {form.mode === "api" && form.source === "craftingstore" && (
            <div className="grid gap-1.5 sm:max-w-md">
              <Label htmlFor="cs-token">{t("storeimp.cs_token")}</Label>
              <Input id="cs-token" type="password" autoComplete="off" spellCheck={false} value={form.token} onChange={(e) => update({ token: e.target.value })} />
              <p className="text-xs text-muted-foreground">{t("storeimp.cs_token_hint")}</p>
            </div>
          )}
          {form.mode === "api" && (
            <p className="flex items-center gap-2 text-sm text-muted-foreground"><InfoIcon aria-hidden className="size-4 shrink-0" />{t("storeimp.keys_note")}</p>
          )}
          {form.mode === "file" && (
            <div className="grid gap-1.5 sm:max-w-md">
              <Label htmlFor="store-file">{t("storeimp.file")}</Label>
              <Input key={form.source} id="store-file" type="file" accept=".json,application/json" onChange={(e) => void onFile(e.target.files?.[0])} />
              <p className="text-xs text-muted-foreground">{fileName ? fileName : t("storeimp.file_hint")}</p>
            </div>
          )}

          <div className="flex items-start gap-3 rounded-md border p-3">
            <Switch id="store-payments" checked={form.includePayments} onCheckedChange={(c) => update({ includePayments: c })} />
            <div className="grid gap-0.5">
              <Label htmlFor="store-payments">{t("storeimp.include_payments")}</Label>
              <p className="text-xs text-muted-foreground">{t("storeimp.include_payments_hint")}</p>
            </div>
          </div>
        </CardContent>
        <CardFooter className="flex flex-wrap items-center gap-2">
          <Button variant="outline" disabled={!canSubmit(form) || busy} onClick={() => preview.mutate()}><EyeIcon aria-hidden />{preview.isPending ? t("storeimp.working") : t("storeimp.preview")}</Button>
          <Button disabled={!result || committed || busy} onClick={() => run.mutate()}><UploadSimpleIcon aria-hidden />{run.isPending ? t("storeimp.importing") : t("storeimp.import")}</Button>
          <FormError message={err(preview.error) ?? err(run.error)} />
        </CardFooter>
      </Card>

      {result && sum && (
        <Card>
          <CardHeader>
            <CardTitle>{committed ? t("storeimp.result_done") : t("storeimp.result_preview")}</CardTitle>
            <CardDescription>{committed ? t("storeimp.done_hint") : t("storeimp.ready_hint")}</CardDescription>
          </CardHeader>
          <CardContent className="grid gap-5">
            <div>
              <p className="mb-2 text-sm font-medium">{t("storeimp.found")}</p>
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-4 lg:grid-cols-7">
                {FOUND_KEYS.map((k) => (
                  <div key={k} className="rounded-md border p-3">
                    <div className="text-xl font-semibold tabular-nums">{result.found[k]}</div>
                    <div className="text-xs text-muted-foreground">{t(`storeimp.found.${k}`)}</div>
                  </div>
                ))}
              </div>
            </div>

            <div className="overflow-x-auto rounded-md border">
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>{t("storeimp.col_record")}</TableHead>
                    <TableHead className="text-right">{committed ? t("storeimp.col_created") : t("storeimp.col_new")}</TableHead>
                    <TableHead className="text-right">{t("storeimp.col_existing")}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {rows.map(([k, c]) => (
                    <TableRow key={k}>
                      <TableCell>{label(k)}</TableCell>
                      <TableCell className="text-right tabular-nums">{c.created}</TableCell>
                      <TableCell className="text-right tabular-nums text-muted-foreground">{c.skipped_existing}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </div>

            <div className="flex flex-wrap gap-2">
              <Badge variant="secondary">{t(committed ? "storeimp.total_created" : "storeimp.total_new", { n: sum.created })}</Badge>
              <Badge variant="outline">{t("storeimp.total_existing", { n: sum.skipped_existing })}</Badge>
              {result.report.warnings.length > 0 && <Badge variant="outline">{t("storeimp.notes", { n: result.report.warnings.length })}</Badge>}
            </div>

            {result.report.warnings.length === 0 ? (
              <Alert><CheckCircleIcon aria-hidden /><AlertTitle>{t("storeimp.no_notes")}</AlertTitle><AlertDescription>{committed ? t("storeimp.done_hint") : t("storeimp.ready_hint")}</AlertDescription></Alert>
            ) : (
              <Alert><WarningIcon aria-hidden /><AlertTitle>{t("storeimp.notes_title")}</AlertTitle>
                <AlertDescription>
                  <ul className="grid max-h-72 w-full gap-1 overflow-y-auto font-mono text-xs">
                    {result.report.warnings.slice(0, 200).map((w, i) => <li key={i} className="border-b py-1 last:border-0">{w}</li>)}
                  </ul>
                  {result.report.warnings.length > 200 && <p className="mt-2 text-xs">{t("storeimp.notes_more", { n: result.report.warnings.length - 200 })}</p>}
                </AlertDescription>
              </Alert>
            )}
          </CardContent>
        </Card>
      )}
    </div>
  );
}
