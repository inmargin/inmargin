/** The mark: the margin and two lines of text. Strings, so the desktop app's plain pages use the same. */
export const MARK = '<rect class="margin" x="4" y="4" width="5" height="24" rx="2.5"/><rect x="14" y="8" width="15" height="5.5" rx="2.75"/><rect x="14" y="18.5" width="10" height="5.5" rx="2.75"/>';
export const mark = (o: { mono?: boolean } = {}) => `<svg class="mark${o.mono ? " mono" : ""}" viewBox="0 0 32 32" aria-hidden="true">${MARK}</svg>`;
/** The mark on a tile: the app's icon, the favicon, the link previews. */
export const TILE = '<rect width="64" height="64" rx="15" fill="#1B2540"/><g transform="translate(13 13) scale(1.1875)"><rect x="4" y="4" width="5" height="24" rx="2.5" fill="#FF7683"/><g fill="#fff"><rect x="14" y="8" width="15" height="5.5" rx="2.75"/><rect x="14" y="18.5" width="10" height="5.5" rx="2.75"/></g></g>';
