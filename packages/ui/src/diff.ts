/** "depend of" → "depend on" as parts: what stays, what goes, what comes. One changed word reads inline (depend ~~of~~
 * on); more, the whole phrase is struck and the fix follows, which reads better than a patchwork (`whole`). */
export type Change = { whole: boolean; before: string; gone: string; came: string; after: string };
export function diff(from: string, to: string): Change {
  const x = from.split(/(\s+)/), y = to.split(/(\s+)/);
  let p = 0; while (p < x.length && p < y.length && x[p] === y[p]) p++;
  let s = 0; while (s < x.length - p && s < y.length - p && x[x.length - 1 - s] === y[y.length - 1 - s]) s++;
  const gone = x.slice(p, x.length - s).join(""), came = y.slice(p, y.length - s).join("");
  const words = (t: string) => t.trim().split(/\s+/).filter(Boolean).length;
  if (words(gone) > 1 || words(came) > 1 || (gone.trim() && came.trim() && p === 0)) return { whole: true, before: "", gone: from, came: to, after: "" };
  return { whole: false, before: x.slice(0, p).join(""), gone, came, after: x.slice(x.length - s).join("") };
}
