import { detect, isLocale, type Locale } from "@inmargin/i18n";

/** The language picked in the web app (its cookie, on the shared domain), else the browser's. */
export function localeOf(headers: { cookie?: string | null; accept?: string | null }): Locale {
  const picked = headers.cookie?.match(/(?:^|;\s*)inmargin_lang=(\w+)/)?.[1];
  return isLocale(picked) ? picked : detect(headers.accept);
}
