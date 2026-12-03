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
