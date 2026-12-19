// Margô (Margo in English and Spanish): the mark's red margin, with eyes. Her face says how a text is doing.
// Strings, so React, the desktop app's plain pages and the marketing pieces draw the same one.

/** The app uses only the first five; the rest are for the site and the social pieces, where she may be silly. */
export const FACES = ["read", "found", "good", "worry", "sleep", "look", "side", "wow", "cheer", "sad"] as const;
export type Face = (typeof FACES)[number];

const RED = "#C92A3B", INK = "#1B2540", EYES = [34, 66] as const;
const each = (f: (x: number, i: number) => string) => EYES.map(f).join("");
const stroke = (d: string, w = 5.5, color = "#fff") => `<path d="${d}" fill="none" stroke="${color}" stroke-width="${w}" stroke-linecap="round"/>`;
const MOUTH: Record<Exclude<Face, "wow" | "cheer">, string> = {
  read: "M44 97h12", found: "M41 99h18", good: "M36 90q14 20 28 0", worry: "M36 101q7-9 14 0t14 0", sleep: "M45 97h10", look: "M42 96q8 6 16 0", side: "M44 99q9-5 16 0", sad: "M40 102q10-11 20 0",
};

/** Eyes and mouth, drawn around (50, 62) in a 100-wide box. */
export function face(f: Face): string {
  let eyes: string;
  if (f === "sleep") eyes = each((x) => stroke(`M${x - 12} 66q12 13 24 0`, 6));
  else if (f === "good" || f === "cheer") eyes = each((x) => stroke(`M${x - 12} 66q12 -17 24 0`, 6));
  else {
    const r = f === "wow" ? 17 : 14, side = f === "side";
    eyes = `<g class="eyes">${each((x) => `<circle cx="${x}" cy="62" r="${r}" fill="#fff"/><circle class="pupil" data-x="${x}" cx="${x + (side ? 6 : 0)}" cy="${side ? 64 : 63}" r="${f === "wow" ? 6 : 7.5}" fill="${INK}"/>`)}</g>`;
    // Half-closed lids: what makes her look unconvinced.
    if (f === "found" || side) eyes += each((x, i) => `<rect x="${x - 17}" y="42" width="34" height="${side ? 15 : 18}" fill="${RED}"${side ? "" : ` transform="rotate(${i ? -8 : 8} ${x} 52)"`}/>`);
    if (f === "worry" || f === "sad") eyes += stroke("M22 44l20-9M78 44l-20-9", 5.5, INK);
  }
  if (f === "wow") return `${eyes}<ellipse cx="50" cy="101" rx="7" ry="9" fill="${INK}"/>`;
  if (f === "cheer") return `${eyes}<path d="M33 88h34q-2 23-17 23t-17-23z" fill="#fff"/>`;
  return eyes + stroke(MOUTH[f]);
}

/** Her whole. `label` names her to who can't see her; without one she is decoration. */
export const margo = (f: Face = "look", label?: string) =>
  `<svg class="margo ${f}" viewBox="0 0 100 240" ${label ? `role="img" aria-label="${label.replace(/[&<>"]/g, "")}"` : 'aria-hidden="true"'}><g class="body"><rect x="10" y="8" width="80" height="330" rx="40" fill="${RED}"/>${face(f)}</g></svg>`;

/** Her eyes follow the pointer, on pages. Returns how to stop. */
export function watchPointer(root: ParentNode = document): () => void {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return () => {};
  const move = (e: PointerEvent) => {
    for (const p of root.querySelectorAll<SVGCircleElement>(".pupil")) {
      const svg = p.ownerSVGElement!, box = svg.viewBox.baseVal, r = svg.getBoundingClientRect();
      if (!r.width || r.bottom < 0 || r.top > innerHeight) continue;
      const k = r.width / box.width, x = Number(p.dataset.x);
      const a = Math.atan2(e.clientY - r.top - (62 - box.y) * k, e.clientX - r.left - (x - box.x) * k);
      p.setAttribute("cx", String(x + Math.cos(a) * 5.5));
      p.setAttribute("cy", String(62 + Math.sin(a) * 5.5));
    }
  };
  addEventListener("pointermove", move, { passive: true });
  return () => removeEventListener("pointermove", move);
}
