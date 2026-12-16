import { expect, test } from "../fixtures";

test("a term in the dictionary isn't marked, until it is removed", async ({ page, user }) => {
  const notes = page.locator(".entry").first().locator(".note");
  await page.getByRole("link", { name: "Dictionary" }).click();
  await page.getByLabel("A name or a term").fill("Hompp");
  await page.getByRole("button", { name: "Add" }).click();
  await expect(page.getByRole("listitem").filter({ hasText: "Hompp" })).toBeVisible();

  await user.sent("The hompp will depend of the review.");
  await page.getByRole("link", { name: "Writing" }).click();
  await expect(notes).toHaveCount(1);
  await expect(notes).toContainText("depend");

  await page.getByRole("link", { name: "Dictionary" }).click();
  await page.getByRole("button", { name: "Remove Hompp" }).click();
  await expect(page.getByText("Nothing here yet")).toBeVisible();
  await user.sent("The hompp will depend of the plan.");
  await page.getByRole("link", { name: "Writing" }).click();
  await expect(page.locator(".entry")).toHaveCount(2);
  await expect(notes).toHaveCount(2);
});

test("the dictionary keeps a term once, and after a reload", async ({ page, user }) => {
  await page.getByRole("link", { name: "Dictionary" }).click();
  for (const term of ["Credit Desk", "credit desk", "Ana"]) {
    await page.getByLabel("A name or a term").fill(term);
    await page.getByRole("button", { name: "Add" }).click();
    await expect(page.getByLabel("A name or a term")).toHaveValue("");
  }
  await page.reload();
  await expect(page.locator(".dictionary li span")).toHaveText(["Ana", "Credit Desk"]);
});
