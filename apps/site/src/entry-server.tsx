import { TAGS } from "@inmargin/i18n";
import { StrictMode } from "react";
import { renderToString } from "react-dom/server";
import { App } from "./App";
import { head, PAGES, path, type Page } from "./pages";

export { PAGES, path, TAGS };
export const render = (page: Page) => ({ head: head(page), body: renderToString(<StrictMode><App {...page} /></StrictMode>) });
