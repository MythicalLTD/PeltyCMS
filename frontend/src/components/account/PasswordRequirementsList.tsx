import { useI18n } from "@/lib/i18n";
import {
  passwordRequirementsItems,
  type PasswordRequirements,
} from "@/lib/passwordRequirements";
import { CheckCircleIcon, CircleIcon } from "@phosphor-icons/react";

/** Live checklist of password policy rules (shown once the user starts typing). */
export function PasswordRequirementsList({
  requirements,
  password,
}: {
  requirements: PasswordRequirements | undefined;
  password: string;
}) {
  const { t } = useI18n();
  if (!requirements || password.length === 0) return null;
  const items = passwordRequirementsItems(requirements, password);
  if (items.length === 0) return null;
  return (
    <ul className="grid gap-1 text-sm" aria-label={t("field.password_requirements")}>
      {items.map((item) => (
        <li
          key={item.id}
          className={item.met ? "flex items-center gap-2 text-success" : "flex items-center gap-2 text-muted-foreground"}
        >
          {item.met ? (
            <CheckCircleIcon className="size-4 shrink-0" aria-hidden />
          ) : (
            <CircleIcon className="size-4 shrink-0" aria-hidden />
          )}
          <span>{t(item.labelKey, item.vars)}</span>
        </li>
      ))}
    </ul>
  );
}
