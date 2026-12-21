import type { ReactNode } from "react";

/** FNV-1a with a final mix, so near-identical ids still differ in every bit. */
function hash(seed: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < seed.length; i++) h = Math.imul(h ^ seed.charCodeAt(i), 0x01000193);
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return (h ^ (h >>> 16)) >>> 0;
}

const SPECIES = ["cat", "bear", "fox", "rabbit", "dog", "koala"] as const;
/** Dark enough that every fur below stands out on them. */
const BACKGROUNDS = ["#1f6579", "#2c5f4f", "#6a3d5b", "#33508a", "#6d5620", "#4a4782", "#7a3a48", "#2b4a5f"];
const FURS = [
  { coat: "#eb9a5f", shade: "#c8713a", light: "#fff0de" },
  { coat: "#f1d3a6", shade: "#d3a76c", light: "#fff8ea" },
  { coat: "#bd8a64", shade: "#93623f", light: "#f3dfc8" },
  { coat: "#a9b6c3", shade: "#7f8e9d", light: "#f1f5f8" },
  { coat: "#eef1f3", shade: "#c5ced6", light: "#ffffff" },
  { coat: "#d9a79a", shade: "#b57a6d", light: "#fdeee9" },
];
const INK = "#1f2430";

/** Traits of the default avatar. The same seed always gives the same animal. */
export function avatarTraits(seed: string) {
  const look = hash(seed);
  const pose = hash(`${seed}:pose`);
  return {
    species: SPECIES[look % SPECIES.length]!,
    background: BACKGROUNDS[(look >>> 8) % BACKGROUNDS.length]!,
    fur: FURS[(look >>> 16) % FURS.length]!,
    marking: pose % 3,
    happy: (pose >>> 8) % 4 === 0,
    tilt: ((pose >>> 16) % 13) - 6,
  };
}

type Fur = (typeof FURS)[number];
const mirror = (half: ReactNode) => <>{half}<g transform="matrix(-1 0 0 1 64 0)">{half}</g></>;

function ears(species: (typeof SPECIES)[number], f: Fur) {
  switch (species) {
    case "cat": return mirror(<><path d="M13.6 33 17 13.8q.5-2.6 2.8-1.1L35 24z" fill={f.coat} /><path d="M18.2 25.5 19.7 17.8l7.3 5.4z" fill={f.shade} /></>);
    case "fox": return mirror(<><path d="M11 33 10 10.5q0-3 2.6-1.2L31 24z" fill={f.shade} /><path d="M15 27 14.5 16l9 7z" fill={f.light} /></>);
    case "bear": return mirror(<><circle cx="17" cy="23" r="7.5" fill={f.coat} /><circle cx="17" cy="23" r="4" fill={f.shade} /></>);
    case "koala": return mirror(<><circle cx="13" cy="28" r="10" fill={f.coat} /><circle cx="13" cy="28" r="6" fill={f.light} /></>);
    case "rabbit": return mirror(<g transform="rotate(-8 24 24)"><ellipse cx="24" cy="16" rx="5.5" ry="14" fill={f.coat} /><ellipse cx="24" cy="17" rx="2.6" ry="10" fill={f.shade} /></g>);
    case "dog": return null;
  }
}

function face(species: (typeof SPECIES)[number], f: Fur) {
  switch (species) {
    case "fox": return (
      <>
        <path d="M32 20c12 0 21 7 21 15 0 9-12 19-21 19s-21-10-21-19c0-8 9-15 21-15z" fill={f.coat} />
        {mirror(<path d="M11.2 36c7-1 16 2 21.2 9v9c-9.4 0-20-9-20.8-18z" fill={f.light} />)}
      </>
    );
    case "koala": return <ellipse cx="32" cy="37" rx="18.5" ry="17" fill={f.coat} />;
    case "dog": return (
      <>
        <ellipse cx="32" cy="36" rx="18" ry="17.5" fill={f.coat} />
        <ellipse cx="32" cy="44" rx="9.5" ry="7.5" fill={f.light} />
        {mirror(<path d="M22 19.5c-8-3-14 3-14 13 0 8 2 13 5.5 13 4.5 0 5-6 5.5-12 .4-5 1.5-9 3-14z" fill={f.shade} />)}
      </>
    );
    default: return (
      <>
        <ellipse cx="32" cy="37" rx="19" ry="17" fill={f.coat} />
        <ellipse cx="32" cy="44.5" rx={species === "bear" ? 9.5 : 8} ry={species === "bear" ? 7 : 5.5} fill={f.light} />
      </>
    );
  }
}

/** Default picture for users without an upload. Drawn locally, so nothing about the user leaves the panel. */
export function GeneratedAvatar({ seed }: { seed: string }) {
  const { species, background, fur, marking, happy, tilt } = avatarTraits(seed);
  return (
    <svg viewBox="0 0 64 64" className="size-full" aria-hidden="true" data-testid="generated-avatar">
      <rect width="64" height="64" fill={background} />
      <g transform={`translate(0 2) rotate(${tilt} 32 40)`}>
        {ears(species, fur)}
        {face(species, fur)}
        {marking === 1 && <path d="M32 20.5c3.5 0 5 1 5 3 0 4-3 9-5 9s-5-5-5-9c0-2 1.5-3 5-3z" fill={fur.light} />}
        {marking === 2 && <ellipse cx="40.5" cy="35" rx="6" ry="6.5" fill={fur.shade} />}
        {happy
          ? <path d="M20.5 36.5q3-4 6 0M37.5 36.5q3-4 6 0" fill="none" stroke={INK} strokeWidth="2.4" strokeLinecap="round" />
          : mirror(<><circle cx="23.5" cy="35" r="2.9" fill={INK} /><circle cx="24.5" cy="34" r=".9" fill="#fff" /></>)}
        {species === "koala"
          ? <rect x="28" y="35.5" width="8" height="11" rx="4" fill={INK} />
          : <path d="M28.8 40.5h6.4q1 0 .5 1L33 44.2q-1 .8-2 0l-2.7-2.7q-.5-1 .5-1z" fill={INK} />}
        {species !== "koala" && <path d="M28 46.2q2 2 4 0 2 2 4 0" fill="none" stroke={INK} strokeWidth="1.6" strokeLinecap="round" />}
      </g>
    </svg>
  );
}
