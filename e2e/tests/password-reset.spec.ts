import { expect, PASSWORD, test } from "../fixtures";

// The test server has no mail account: the email waits in the auth server's outbox, on its internal port.
async function resetLink(email: string) {
  const res = await fetch(`http://localhost:41716/internal/outbox?to=${encodeURIComponent(email)}`, { headers: { authorization: `Bearer ${process.env.INTERNAL_SECRET}` } });
  const { items } = (await res.json()) as { items: { text: string }[] };
  return items[0]?.text.match(/https?:\/\/\S+/)?.[0];
}

test("a forgotten password is replaced through the emailed link", async ({ page, user }) => {
  await page.getByRole("button", { name: "Sign out" }).click();
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("link", { name: "Forgot your password?" }).click();
  await page.getByLabel("Email").fill(user.email);
  await page.getByRole("button", { name: "Send the link" }).click();
  await expect(page.getByRole("heading", { name: "Check your email" })).toBeVisible();

  // Opened from the email in another tab, as it usually is.
  let link: string | undefined;
  await expect.poll(async () => (link = await resetLink(user.email))).toBeTruthy();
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

  // The link works once.
  await tab.goto(link!);
  await expect(tab.getByRole("alert")).toHaveText("This link has expired or was already used. Ask for a new one.");
});
