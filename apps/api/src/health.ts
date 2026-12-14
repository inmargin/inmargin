// GET /healthz: alive, and which build is running. `version` is the commit the image was built from (BUILD_SHA, set by
// deploy.yml to the image tag; "dev" elsewhere). The desktop release waits for it before shipping an app that needs
// this API (.github/workflows/desktop-release.yml).
import type { Context } from "hono";

export const healthz = (c: Context) => c.json({ status: "ok", version: process.env.BUILD_SHA || "dev" });
