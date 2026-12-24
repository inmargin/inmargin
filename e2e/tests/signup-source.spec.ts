// Where a new account came from and on what it was made: known from the address, or asked, and never required.
import { randomUUID } from "node:crypto";
import { expect, PASSWORD, test } from "../fixtures";

const AUTH = "http://localhost:41710", ASK = "How did you hear about us?";

/** What the sign-up page keeps, as the worker reads it: no email there, so the newest account made on that platform. */
async function kept(since: string, platform: string) {
  const res = await fetch(`http://localhost:41716/internal/signups?since=${since}`, { headers: { authorization: `Bearer ${process.env.INTERNAL_SECRET}` } });
  return ((await res.json()) as { items: { source: unknown; platform: string | null }[] }).items.filter((s) => s.platform === platform).at(-1)?.source;
}

/** The address the desktop app opens in the browser. */
const desktop = () => `${AUTH}/api/auth/oauth2/authorize?${new URLSearchParams({
  response_type: "code", client_id: "inmargin-desktop", redirect_uri: "http://127.0.0.1:41719/callback", scope: "openid profile email",
  state: randomUUID(), code_challenge: "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM", code_challenge_method: "S256" })}`;

test.describe("from the app on Windows", () => {
  test.describe.configure({ mode: "serial" });   // each looks for the newest account made on Windows
  test.use({ userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140.0.0.0 Safari/537.36" });
  for (const [answer, source] of [["Instagram", { utm_source: "instagram", utm_medium: "told" }], [null, null]] as const) {
    test(`asked, ${answer ? "answered" : "and left empty"}`, async ({ page }) => {
      const since = new Date().toISOString();
      await page.goto(desktop());
      await page.getByRole("link", { name: "Create an account" }).click();
      await page.getByLabel("Email").fill(`e2e+${randomUUID()}@inmargin.dev`);
      await page.getByLabel("Password").fill(PASSWORD);
      if (answer) await page.getByLabel(ASK).selectOption(answer); else await expect(page.getByLabel(ASK)).toHaveValue("");
      const back = page.waitForRequest(/^http:\/\/127\.0\.0\.1:41719\/callback\?code=/);   // where the app listens
      await page.getByRole("button", { name: "Create account" }).click();
      await back;
      expect(await kept(since, "windows")).toEqual(source);
    });
  }
});

test("not asked when the address says it", async ({ page }) => {
  await page.goto("/?utm_source=instagram&utm_medium=referral");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("link", { name: "Create an account" }).click();
  await expect(page.getByLabel("Email")).toBeVisible();
  await expect(page.getByLabel(ASK)).toHaveCount(0);
});
