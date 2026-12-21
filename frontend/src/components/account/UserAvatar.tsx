import { Avatar, AvatarFallback, AvatarImage } from "@/components/ui/avatar";
import { GeneratedAvatar } from "./GeneratedAvatar";

/** Up to two initials from a display name or e-mail ("Ana Pop" -> "AP", "ana@x.ro" -> "AN"). */
export function initials(name?: string | null, email?: string | null): string {
  const src = (name || "").trim();
  if (src) {
    const parts = src.split(/\s+/);
    const first = parts[0] ?? "";
    const last = parts.length > 1 ? (parts[parts.length - 1] ?? "") : "";
    return (last ? first.slice(0, 1) + last.slice(0, 1) : first.slice(0, 2)).toUpperCase();
  }
  return ((email || "?").split("@")[0] ?? "?").slice(0, 2).toUpperCase();
}

/**
 * Uploaded picture, or a generated animal when the user has none (no Gravatar).
 * Initials show while an upload loads or fails, and for entries with no account (e.g. "System").
 */
export function UserAvatar({ userId, version, name, email, size = "default", className }: {
  userId?: string | null; version?: number | null; name?: string | null; email?: string | null;
  size?: "sm" | "default" | "lg"; className?: string;
}) {
  const px = size === "lg" ? 256 : 64;
  const hasUpload = !!userId && version != null;
  const seed = userId || email;
  return (
    <Avatar size={size} className={className}>
      {hasUpload && <AvatarImage src={`/api/v1/avatars/${userId}?s=${px}&v=${version}`} alt="" />}
      <AvatarFallback className="bg-primary/15 font-medium text-primary">
        {!hasUpload && seed ? <GeneratedAvatar seed={seed} /> : initials(name, email)}
      </AvatarFallback>
    </Avatar>
  );
}
