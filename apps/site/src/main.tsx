import "@inmargin/ui/styles.css";
import "./styles.css";
import { StrictMode } from "react";
import { createRoot, hydrateRoot } from "react-dom/client";
import { App } from "./App";
import { pageAt } from "./pages";

const root = document.getElementById("root")!, app = <StrictMode><App {...pageAt(location.pathname)} /></StrictMode>;
// The dev server's page is empty; the built one is prerendered.
if (root.firstElementChild) hydrateRoot(root, app);
else createRoot(root).render(app);
