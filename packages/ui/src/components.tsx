// React components without data or routes: what they show comes in as props.
import type { ReactNode } from "react";
import { diff } from "./diff";
import { margo, type Face } from "./margo";
import { MARK } from "./mark";

export const Mark = ({ mono }: { mono?: boolean }) => <svg className={`mark${mono ? " mono" : ""}`} viewBox="0 0 32 32" aria-hidden="true" dangerouslySetInnerHTML={{ __html: MARK }} />;
export const Logo = () => <span className="logo"><Mark />InMargin</span>;
/** Margô. Give her a height; her body is cut where her box ends (`.peek`), or goes on under what covers it. */
export const Margo = ({ face = "look", label, className = "" }: { face?: Face; label?: string; className?: string }) => (
  <span className={`peek ${className}`} dangerouslySetInnerHTML={{ __html: margo(face, label) }} />
);

/** What was written, struck, and what it should be. Spaces around a changed word stay outside its strike. */
export function Diff({ from, to }: { from: string; to: string }): ReactNode {
  const d = diff(from, to), lead = (t: string) => t.match(/^\s*/)![0], trail = (t: string) => t.match(/\s*$/)![0];
  if (d.whole) return <span className="diff"><del>{d.gone}</del> <span aria-hidden="true">→</span> <ins>{d.came}</ins></span>;
  return (
    <span className="diff">
      {d.before}
      {d.gone.trim() && <>{lead(d.gone)}<del>{d.gone.trim()}</del>{trail(d.gone)}</>}
      {d.gone.trim() && d.came.trim() ? " " : ""}
      {d.came.trim() && <>{lead(d.came)}<ins>{d.came.trim()}</ins>{trail(d.came)}</>}
      {d.after}
    </span>
  );
}
