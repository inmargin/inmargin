import { expect, test } from "../fixtures";

test("a sent text shows up with its mistake, can be found, and forgotten", { tag: "@critical" }, async ({ page, user }) => {
  await user.sent("It will depend of the review.");
  await user.sent("The deploy went fine.");
  await page.getByRole("link", { name: "Writing" }).click();

  const wrong = page.locator(".entry", { hasText: "the review" });
  await expect(wrong.locator("mark")).toHaveText("depend of");
  await expect(wrong.locator(".fix del")).toHaveText("of");
  await expect(wrong.locator(".fix ins")).toHaveText("on");
  const fine = page.locator(".entry", { hasText: "The deploy went fine." });
  await expect(fine).toContainText("Nothing to change.");

  const search = page.getByRole("searchbox", { name: "Find words you wrote" });
  await search.fill("review");
  await search.press("Enter");
  await expect(fine).toBeHidden();
  await expect(wrong).toBeVisible();

  page.once("dialog", (d) => d.accept());
  await wrong.getByRole("button", { name: "Forget" }).click();
  await expect(wrong).toBeHidden();
  await page.reload();
  await expect(page.getByText("Nothing with “review”.")).toBeVisible();
});

test("a text stays when forgetting it is cancelled", async ({ page, user }) => {
  await user.sent("The deploy went fine.");
  await page.getByRole("link", { name: "Writing" }).click();
  const entry = page.locator(".entry", { hasText: "The deploy went fine." });
  const deleted: string[] = [];
  page.on("request", (r) => { if (r.method() === "DELETE") deleted.push(r.url()); });
  page.once("dialog", (d) => d.dismiss());
  await entry.getByRole("button", { name: "Forget" }).click();
  await page.reload();
  await expect(entry).toBeVisible();
  expect(deleted).toEqual([]);
});

test("a note's explanation can be read", async ({ page, user }) => {
  await user.sent("It will depend of the review.");
  await page.getByRole("link", { name: "Writing" }).click();
  const why = page.locator(".note .why");
  await expect(why).toContainText("depend");
  const paper = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  await expect(why).not.toHaveCSS("color", paper);
});

test("older texts are still only the ones searched for", async ({ page, user }) => {
  const at = (minutes: number) => ({ language: "en", issues: [], captured_at: new Date(Date.now() - minutes * 60_000).toISOString() });
  for (let i = 0; i < 31; i++) await user.sent(`Release ${i} is out.`, at(i));
  await user.sent("Lunch at noon?", at(60));
  await page.getByRole("link", { name: "Writing" }).click();
  const search = page.getByRole("searchbox", { name: "Find words you wrote" });
  await search.fill("release");
  await search.press("Enter");
  await expect(page).toHaveURL(/q=release/);
  await expect(page.locator(".entry")).toHaveCount(30);
  await page.getByRole("button", { name: "Show older" }).click();
  await expect(page.locator(".entry", { hasText: "Release 30 is out." })).toBeVisible();
  await expect(page.locator(".entry")).toHaveCount(31);
});

test("a double click on “Show older” shows the older texts once", async ({ page, user }) => {
  for (let i = 0; i < 31; i++) await user.sent(`Release ${i} is out.`, { language: "en", issues: [], captured_at: new Date(Date.now() - i * 60_000).toISOString() });
  await page.getByRole("link", { name: "Writing" }).click();
  await expect(page.locator(".entry")).toHaveCount(30);
  const older: string[] = [];
  page.on("request", (r) => { if (r.method() === "GET" && r.url().includes("cursor=")) older.push(r.url()); });
  await page.getByRole("button", { name: "Show older" }).dblclick();
  await expect(page.locator(".entry", { hasText: "Release 30 is out." }).first()).toBeVisible();
  // Counted by what was asked for: the second answer may arrive after the page looks right.
  expect(older).toHaveLength(1);
});
