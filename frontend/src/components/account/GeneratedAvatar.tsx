/** FNV-1a with a final mix, so near-identical ids still differ in every bit. */
function hash(seed: string): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < seed.length; i++) h = Math.imul(h ^ seed.charCodeAt(i), 0x01000193);
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return (h ^ (h >>> 16)) >>> 0;
}

/** Traits of the default avatar. The same seed always gives the same face. */
export function avatarTraits(seed: string) {
  const look = hash(seed);
  const pose = hash(`${seed}:pose`);
  const hue = look % 360;
  return {
    background: `hsl(${hue} 65% 45%)`,
    face: `hsl(${(hue + 40 + ((look >>> 9) % 5) * 60) % 360} 85% 80%)`,
    eyes: (look >>> 14) % 3,
    mouth: (look >>> 18) % 4,
    tilt: (pose % 41) - 20,
    x: ((pose >>> 8) % 9) - 4,
    y: ((pose >>> 14) % 5) + 3,
  };
}

const INK = "#1f2430";
const MOUTHS = ["M25 39q7 7 14 0", "M25 38h14a7 7 0 0 1-14 0z", "M27 40h10", "M27 41q6 2 11-3"];

/** Default picture for users without an upload. Drawn locally, so nothing about the user leaves the panel. */
export function GeneratedAvatar({ seed }: { seed: string }) {
  const a = avatarTraits(seed);
  return (
    <svg viewBox="0 0 64 64" className="size-full" aria-hidden="true" data-testid="generated-avatar">
      <rect width="64" height="64" fill={a.background} />
      <g transform={`translate(${a.x} ${a.y}) rotate(${a.tilt} 32 32)`}>
        <rect x="10" y="12" width="44" height="60" rx="20" fill={a.face} />
        <g fill="none" stroke={INK} strokeWidth="3" strokeLinecap="round" strokeLinejoin="round">
          {a.eyes === 0 && <path d="M24 28v.01M40 28v.01" strokeWidth="6" />}
          {a.eyes === 1 && <path d="M24 26v5M40 26v5" strokeWidth="4" />}
          {a.eyes === 2 && <path d="M20 30q4-5 8 0M36 30q4-5 8 0" />}
          <path d={MOUTHS[a.mouth]} fill={a.mouth === 1 ? INK : "none"} />
        </g>
      </g>
    </svg>
  );
}
