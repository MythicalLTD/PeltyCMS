/** Offline EU VAT format helpers (mirror pelty-billing length/charset checks). */

const EU_PREFIX: Record<string, string> = {
  AT: "AT", BE: "BE", BG: "BG", CY: "CY", CZ: "CZ", DE: "DE", DK: "DK", EE: "EE",
  EL: "EL", ES: "ES", FI: "FI", FR: "FR", GR: "EL", HR: "HR", HU: "HU", IE: "IE",
  IT: "IT", LT: "LT", LU: "LU", LV: "LV", MT: "MT", NL: "NL", PL: "PL", PT: "PT",
  RO: "RO", SE: "SE", SI: "SI", SK: "SK", XI: "XI", GB: "GB",
};

/** Strip separators and uppercase; prepend country prefix when missing. */
export function normalizeVat(country: string, raw: string): string {
  const cleaned = raw.replace(/[^a-zA-Z0-9]/g, "").toUpperCase();
  if (!cleaned) return "";
  if (/^[A-Z]{2}/.test(cleaned)) {
    return cleaned.startsWith("GR") ? `EL${cleaned.slice(2)}` : cleaned;
  }
  const cc = (country || "").trim().toUpperCase();
  const prefix = EU_PREFIX[cc];
  return prefix ? `${prefix}${cleaned}` : cleaned;
}

function digits(s: string, lens: number[]): boolean {
  return lens.includes(s.length) && /^\d+$/.test(s);
}

/** Format-only check (not a VIES registration check). */
export function vatFormatOk(vat: string): boolean {
  if (vat.length < 4 || !/^[A-Z0-9]+$/.test(vat)) return false;
  const cc = vat.slice(0, 2);
  const num = vat.slice(2);
  switch (cc) {
    case "AT":
      return num.length === 9 && num.startsWith("U") && digits(num.slice(1), [8]);
    case "BE":
      return digits(num, [10]);
    case "BG":
      return digits(num, [9, 10]);
    case "CY":
      return num.length === 9 && digits(num.slice(0, 8), [8]) && /^[A-Z]$/.test(num[8]!);
    case "CZ":
      return digits(num, [8, 9, 10]);
    case "DE":
    case "EE":
    case "EL":
    case "PT":
      return digits(num, [9]);
    case "DK":
    case "FI":
    case "HU":
    case "LU":
    case "MT":
    case "SI":
      return digits(num, [8]);
    case "ES":
    case "IE":
      return (num.length === 8 || num.length === 9) && /^[A-Z0-9]+$/.test(num);
    case "FR":
      return num.length === 11 && /^[A-Z0-9]{2}\d{9}$/.test(num);
    case "HR":
    case "IT":
    case "LV":
      return digits(num, [11]);
    case "LT":
      return digits(num, [9, 12]);
    case "NL":
      return num.length === 12 && num[9] === "B" && digits(num.slice(0, 9), [9]) && digits(num.slice(10), [2]);
    case "PL":
    case "SK":
      return digits(num, [10]);
    case "RO":
      return digits(num, [2, 3, 4, 5, 6, 7, 8, 9, 10]);
    case "SE":
      return digits(num, [12]);
    case "GB":
    case "XI":
      return digits(num, [9, 12]) || /^(GD|HA)\d{3}$/.test(num);
    default:
      return false;
  }
}

export type VatHint = "empty" | "ok" | "invalid";

/** UX hint for a VAT field before save / VIES. */
export function vatHint(country: string, raw: string): VatHint {
  const v = normalizeVat(country, raw);
  if (!v) return "empty";
  return vatFormatOk(v) ? "ok" : "invalid";
}
