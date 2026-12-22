// `user`: a person of the test's own, signed up through the web app as anyone would, so tests never share data.
import { test as base, expect, type Page } from "@playwright/test";
import { randomUUID } from "node:crypto";

export const PASSWORD = "e2e-password-1";

export type User = {
  email: string;
  /** A message sent from another app (desktop.js). Resolves once it is checked. */
  sent: (text: string, more?: Record<string, unknown>) => Promise<void>;
};

export async function signUp(page: Page, email: string) {
  await page.goto("/");
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("link", { name: /create|sign up/i }).click();
  await page.getByLabel("Name").fill("E2E");
  await page.getByLabel("Email").fill(email);
  await page.getByLabel("Password").fill(PASSWORD);
  await page.getByRole("button", { name: "Create account" }).click();
  await expect(page.getByRole("link", { name: "Home" })).toBeVisible();
}

export const test = base.extend<{ user: User }>({
  user: async ({ page }, use) => {
    await page.addInitScript({ path: "desktop.js" });
    const email = `e2e+${randomUUID()}@inmargin.dev`;
    await signUp(page, email);
    await use({ email, sent: (text, more) => page.evaluate(([t, m]) => (window as any).sent(t, m), [text, more] as const) });
  },
});
export { expect };
