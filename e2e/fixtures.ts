// `user`: a person of the test's own, signed up through the web app as anyone would, so tests never share data.
import { test as base, expect, type Page } from "@playwright/test";
import { randomUUID } from "node:crypto";

const API = process.env.API_URL ?? "http://localhost:41711";
export const PASSWORD = "e2e-password-1";

export type User = {
  email: string;
  /** What the desktop app does when a message goes out; the worker checks it. Resolves once it is checked. */
  sent: (text: string) => Promise<void>;
};

async function signUp(page: Page, email: string) {
  await page.goto("/");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("link", { name: /create|sign up/i }).click();
  await page.getByLabel("Name").fill("E2E");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button").click();
  await expect(page.getByRole("link", { name: "Overview" })).toBeVisible();
}

export const test = base.extend<{ user: User }>({
  user: async ({ page }, use) => {
    const email = `e2e+${randomUUID()}@inmargin.dev`;
    await signUp(page, email);
    const token = await page.evaluate(() => JSON.parse(localStorage.getItem("inmargin.tokens")!).access as string);
    const headers = { authorization: `Bearer ${token}` };
    await use({
      email,
      async sent(text) {
        const id = randomUUID();
        const res = await page.request.post(`${API}/v1/samples`, { headers, data: { id, text, source: "typing", captured_at: new Date().toISOString(), issues: null } });
        expect(res.ok(), await res.text()).toBe(true);
        await expect.poll(async () => (await (await page.request.get(`${API}/v1/samples/${id}`, { headers })).json()).checked).toBe(true);
      },
    });
  },
});
export { expect };
