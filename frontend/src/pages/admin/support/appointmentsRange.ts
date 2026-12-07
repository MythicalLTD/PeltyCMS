/** Date-window presets for the staff appointments list. */
export type AppointmentRange = "upcoming" | "today" | "week" | "all";

function pad(n: number) {
  return String(n).padStart(2, "0");
}

function isoDay(d: Date) {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function appointmentRange(
  range: AppointmentRange,
  now: Date,
): { from?: string; to?: string } {
  const today = isoDay(now);
  if (range === "all") return {};
  if (range === "today") return { from: today, to: today };
  if (range === "week") {
    const end = new Date(now);
    end.setDate(end.getDate() + 6);
    return { from: today, to: isoDay(end) };
  }
  // upcoming: from today, no upper bound
  return { from: today };
}
