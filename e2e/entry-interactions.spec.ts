import { expect, test } from "@playwright/test";
import { fictionalPassword } from "../src/test/fixture";

test("search position, safe delete menu, copy expiry and right drawer", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/e2e/fixture.html");
  await page
    .getByLabel("Master password", { exact: true })
    .fill(fictionalPassword);
  await page.getByRole("button", { name: "Unlock vault", exact: true }).click();
  await expect(page.locator(".sidebar .brand")).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Quick search", exact: true }),
  ).toHaveCount(0);
  await page.keyboard.press("Control+p");
  const search = page.getByRole("dialog", { name: "Quick search" });
  await expect(search.getByRole("textbox")).toBeFocused();
  const bounds = (await search.boundingBox())!;
  expect(Math.abs(bounds.x + bounds.width / 2 - 720)).toBeLessThan(2);
  expect(bounds.y).toBeGreaterThan(50);
  expect(bounds.y).toBeLessThan(300);
  await page.keyboard.press("Escape");

  const row = page.getByRole("row").filter({ hasText: "Fictional Mail" });
  await expect(
    row.getByRole("button", { name: "Delete", exact: true }),
  ).toHaveCount(0);
  const more = row.getByRole("button", { name: "More", exact: true });
  await more.click();
  await expect(
    page.getByRole("menuitem", { name: "Copy username" }),
  ).toBeFocused();
  await page.getByRole("menuitem", { name: "Delete" }).click();
  const confirm = page.getByRole("dialog", { name: "Delete this entry?" });
  await expect(confirm).toBeVisible();
  await confirm.getByRole("button", { name: "Cancel" }).click();
  await expect(more).toBeFocused();

  await page.clock.install();
  await row.getByRole("button", { name: "Copy password" }).click();
  await expect(page.getByRole("status")).toHaveText(
    /Password copied successfully/,
  );
  await page.screenshot({ path: "evidence/entry-copy-success.png" });
  await page.clock.fastForward(3000);
  await expect(page.getByRole("status")).toBeVisible();
  await page.clock.fastForward(1000);
  await expect(page.locator(".copy-success-toast")).toHaveCount(0);

  const view = row.getByRole("button", { name: "View", exact: true });
  await view.click();
  const drawer = page.getByRole("dialog", { name: "Entry details" });
  await expect(
    drawer.getByRole("button", { name: "Reveal password" }),
  ).toBeVisible();
  await page.clock.fastForward(200);
  const drawerBounds = (await drawer.boundingBox())!;
  expect(Math.abs(drawerBounds.x + drawerBounds.width - 1440)).toBeLessThan(1);
  expect(drawerBounds.height).toBe(900);
  expect(
    await page
      .locator("#root")
      .evaluate((element) => (element as HTMLElement).inert),
  ).toBe(true);
  await page.keyboard.press("Escape");
  await expect(drawer).toHaveCount(0);
  await expect(view).toBeFocused();
  expect(
    await page
      .locator("#root")
      .evaluate((element) => (element as HTMLElement).inert),
  ).toBe(false);
});
