import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api";

export interface GeoCountry { code: string; name: string }
export interface GeoState { code: string; name: string; country: string }

// Country / region lists are static. Timers above 2^31-1 ms (~24.8 days) overflow
// and fire at once, so a 30-day stale/gc time dropped the cache right away;
// Infinity keeps it for the session without a timer.
const STATIC = Number.POSITIVE_INFINITY;

export function useCountries() {
  return useQuery({
    queryKey: ["public", "geo", "countries"],
    queryFn: () => api<{ items: GeoCountry[] }>("/public/geo/countries"),
    staleTime: STATIC,
    gcTime: STATIC,
  });
}

export function useStates(country: string) {
  const code = country.trim().toUpperCase();
  const ok = /^[A-Z]{2}$/.test(code);
  return useQuery({
    queryKey: ["public", "geo", "states", code],
    queryFn: () => api<{ country: string; items: GeoState[] }>(`/public/geo/states?country=${code}`),
    enabled: ok,
    staleTime: STATIC,
    gcTime: STATIC,
  });
}
