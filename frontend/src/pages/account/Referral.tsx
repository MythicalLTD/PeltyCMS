import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { GiftIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { api } from "@/lib/api";
import { useI18n } from "@/lib/i18n";
import { useModules } from "@/lib/modules";
import { normalizeCreatorCode } from "@/lib/creatorCodes";

export function ReferralLandingPage() {
  const { t } = useI18n();
  const { code = "" } = useParams();
  const navigate = useNavigate();
  const { enabled, loaded: modulesLoaded } = useModules();
  const [invalid, setInvalid] = useState(false);
  const [checkoutOk, setCheckoutOk] = useState(false);

  useEffect(() => {
    if (!modulesLoaded) return undefined;
    let live = true;
    api<{ valid: boolean }>("/affiliates/track", { method: "POST", body: { code } })
      .then((r) => {
        if (!live) return undefined;
        if (!r.valid) {
          setInvalid(true);
          return undefined;
        }
        if (!enabled.has("creator_codes")) {
          navigate("/register", { replace: true });
          return undefined;
        }
        const norm = normalizeCreatorCode(code) ?? code.trim().toLowerCase();
        return api<{ code: string }>(`/public/creator-codes/${encodeURIComponent(norm)}`)
          .then(() => live && setCheckoutOk(true))
          .catch(() => live && setCheckoutOk(false));
      })
      .catch(() => live && setInvalid(true));
    return () => { live = false; };
  }, [code, navigate, enabled, modulesLoaded]);

  const shopTo = enabled.has("creator_codes") && checkoutOk
    ? `/order?creator_code=${encodeURIComponent(normalizeCreatorCode(code) ?? code)}`
    : "/store";

  if (!invalid && enabled.has("creator_codes") && !checkoutOk && modulesLoaded) {
    return (
      <div className="flex min-h-svh items-center justify-center p-4">
        <Card className="w-full max-w-sm text-center">
          <CardHeader className="items-center">
            <GiftIcon className="mx-auto size-10 text-primary" />
            <CardTitle>{t("affiliate.landing_title")}</CardTitle>
          </CardHeader>
          <CardContent>
            <p className="text-sm text-muted-foreground">{t("affiliate.landing_body")}</p>
          </CardContent>
        </Card>
      </div>
    );
  }

  return (
    <div className="flex min-h-svh items-center justify-center p-4">
      <Card className="w-full max-w-sm text-center">
        <CardHeader className="items-center">
          <GiftIcon className="mx-auto size-10 text-primary" />
          <CardTitle>{t("affiliate.landing_title")}</CardTitle>
        </CardHeader>
        <CardContent className="grid gap-4">
          <p className="text-sm text-muted-foreground">{invalid ? t("affiliate.landing_invalid") : t("affiliate.landing_body")}</p>
          <div className="grid gap-2">
            <Button asChild><Link to="/register">{t("affiliate.landing_cta")}</Link></Button>
            {enabled.has("creator_codes") && checkoutOk && !invalid && (
              <Button variant="outline" asChild><Link to={shopTo}>{t("affiliate.landing_checkout")}</Link></Button>
            )}
          </div>
        </CardContent>
      </Card>
    </div>
  );
}