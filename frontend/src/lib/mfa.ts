/** Canonical backup/recovery code length (no dash or spaces). */
const BACKUP_LEN = 10;

function backupNorm(code: string): string {
  return code.replace(/[^0-9a-zA-Z]/g, "").toLowerCase();
}

/** Login or confirm step: 6-digit TOTP or a full backup/recovery code. */
export function mfaSecondFactorReady(code: string, backupMode: boolean): boolean {
  const trimmed = code.trim();
  if (backupMode) return backupNorm(trimmed).length >= BACKUP_LEN;
  return trimmed.replace(/\s/g, "").length >= 6;
}

/** Disable / regenerate: accept either factor type. */
export function mfaConfirmReady(code: string): boolean {
  const trimmed = code.trim();
  const digits = trimmed.replace(/\s/g, "");
  if (/^\d{6}$/.test(digits)) return true;
  return backupNorm(trimmed).length >= BACKUP_LEN;
}