// The pages: the landing with its two tops (the margin; "direct", for a later test: not indexed, its address is the
// first one's for search engines), and what InMargin reads and keeps. Each in three languages.
import { LOCALES, TAGS, type Locale } from "@inmargin/i18n";
import { CONTENT } from "./content";
import { PRIVACY } from "./privacy";

export const SITE = "https://inmargin.dev", GITHUB = "https://github.com/inmargin/inmargin";
/** The signed builds: the latest GitHub release's, under fixed names. */
export const DOWNLOAD = { mac: `${GITHUB}/releases/latest/download/InMargin.dmg`, win: `${GITHUB}/releases/latest/download/InMargin-setup.exe` };

export const KINDS = ["", "direct", "privacy"] as const;
export type Kind = (typeof KINDS)[number];
export type Page = { locale: Locale; kind: Kind };
export const path = (locale: Locale, kind: Kind = "") => `/${[locale === "en" ? "" : locale, kind].filter(Boolean).join("/")}`;
export const PAGES: Page[] = LOCALES.flatMap((locale) => KINDS.map((kind) => ({ locale, kind })));
export const pageAt = (pathname: string): Page => PAGES.find((p) => path(p.locale, p.kind) === (pathname.replace(/\/$/, "") || "/")) ?? { locale: "en", kind: "" };

const OG: Record<Locale, string> = { en: "en_US", pt: "pt_BR", es: "es_LA" };
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");

/** The part of <head> that changes with the page. */
export function head({ locale, kind }: Page): string {
  const c = CONTENT[locale], title = kind === "privacy" ? `${PRIVACY[locale].title} · InMargin` : c.title, description = kind === "privacy" ? PRIVACY[locale].lead : c.description;
  const shown: Kind = kind === "direct" ? "" : kind, url = SITE + path(locale, shown), image = `${SITE}/og-${locale}.png`;
  const meta = (k: "name" | "property", n: string, v: string) => `<meta ${k}="${n}" content="${esc(v)}" />`;
  const other = (lang: string, href: string) => `<link rel="alternate" hreflang="${lang}" href="${href}" />`;
  const data = {
    "@context": "https://schema.org", "@type": "SoftwareApplication", name: "InMargin", url: SITE + path(locale), inLanguage: TAGS[locale], description: c.description, image,
    applicationCategory: "ProductivityApplication", operatingSystem: "macOS 14 or later (Apple silicon), Windows 10 and 11", downloadUrl: DOWNLOAD.mac, offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
  };
  return [
    `<title>${esc(title)}</title>`, meta("name", "description", description), `<link rel="canonical" href="${url}" />`, ...(kind === "direct" ? [meta("name", "robots", "noindex")] : []),
    ...LOCALES.map((l) => other(l, SITE + path(l, shown))), other("x-default", SITE + path("en", shown)),
    meta("property", "og:type", "website"), meta("property", "og:site_name", "InMargin"), meta("property", "og:url", url), meta("property", "og:title", kind === "privacy" ? title : c.h), meta("property", "og:description", description),
    meta("property", "og:locale", OG[locale]), meta("property", "og:image", image), meta("property", "og:image:width", "1200"), meta("property", "og:image:height", "630"), meta("name", "twitter:card", "summary_large_image"),
    `<script type="application/ld+json">${JSON.stringify(data).replace(/</g, "\\u003c")}</script>`,
  ].join("\n    ");
}
