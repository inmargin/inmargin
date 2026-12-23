import { expect, PASSWORD, test } from "../fixtures";

// The test server has no mail account: the email waits in the auth server's outbox, on its internal port.
async function resetLinks(email: string) {
  const res = await fetch(`http://localhost:41716/internal/outbox?to=${encodeURIComponent(email)}`, { headers: { authorization: `Bearer ${process.env.INTERNAL_SECRET}` } });
  const { items } = (await res.json()) as { items: { text: string }[] };
  return items.map((m) => m.text.match(/https?:\/\/\S+/)?.[0]).filter(Boolean) as string[];
}

test("a forgotten password is replaced through the emailed link", async ({ page, user }) => {
  await page.getByRole("button", { name: "Sign out" }).click();
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("link", { name: "Forgot your password?" }).click();
  await page.getByLabel("Email").fill(user.email);
  await page.getByRole("button", { name: "Send the link" }).click();
  await expect(page.getByRole("heading", { name: "Check your email" })).toBeVisible();
  // Asked twice: the first email didn't seem to arrive.
  await page.getByRole("link", { name: "Back to sign in" }).click();
  await page.getByRole("link", { name: "Forgot your password?" }).click();
  await page.getByLabel("Email").fill(user.email);
  await page.getByRole("button", { name: "Send the link" }).click();
  await expect(page.getByRole("heading", { name: "Check your email" })).toBeVisible();

  // Opened from the email in another tab, as it usually is.
  let links: string[] = [];
  await expect.poll(async () => (links = await resetLinks(user.email)).length).toBe(2);
  const [link, older] = links;
  const tab = await page.context().newPage();
  await tab.goto(link!);
  await tab.getByLabel(/Password/).fill("a-new-password-2");
  await tab.getByRole("button", { name: "Save password" }).click();
  await expect(tab.getByRole("heading", { name: "Password changed" })).toBeVisible();

  await tab.getByRole("link", { name: "Open InMargin" }).click();
  await tab.getByRole("button", { name: "Sign in" }).click();
  await tab.getByLabel("Email").fill(user.email);
  await tab.getByLabel("Password").fill(PASSWORD);
  await tab.getByRole("button", { name: "Sign in" }).click();
  await expect(tab.getByRole("alert")).toBeVisible();
  await tab.getByLabel("Email").fill(user.email);
  await tab.getByLabel("Password").fill("a-new-password-2");
  await tab.getByRole("button", { name: "Sign in" }).click();
  await expect(tab.getByRole("heading", { name: "Write a sentence to see how it works." })).toBeVisible();

  // Each link works once, and the new password ends the other one too.
  for (const l of [link, older]) {
    await tab.goto(l!);
    await expect(tab.getByRole("alert")).toHaveText("This link has expired or was already used. Ask for a new one.");
  }
});
