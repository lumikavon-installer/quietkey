import { expect, test } from "@playwright/test";

for (const viewport of [
  { width: 680, height: 520 },
  { width: 420, height: 400 },
]) {
  test(`quick access keeps its actions visible at ${viewport.width}×${viewport.height}`, async ({
    page,
  }) => {
    await page.setViewportSize(viewport);
    await page.goto("/e2e/quick-access.html?pin=1");
    await page.getByLabel("PIN", { exact: true }).fill("1234");
    await page
      .getByRole("button", { name: "Authenticate", exact: true })
      .click();
    await page.getByRole("combobox").fill("mail");
    await expect(page.getByRole("row")).toHaveCount(20);
    for (const label of [
      "Copy password",
      "Copy username",
      "Copy website",
      "Open website",
    ]) {
      await expect(
        page.getByRole("button", { name: label, exact: true }),
      ).toBeInViewport();
    }
    const geometry = await page.evaluate(() => {
      const results = document.querySelector(".quick-access-results")!;
      return {
        scrolling: results.scrollHeight > results.clientHeight,
        overflowing: document.documentElement.scrollHeight > innerHeight,
      };
    });
    expect(geometry).toEqual({ scrolling: true, overflowing: false });
    const input = page.getByRole("combobox");
    await input.press("ArrowDown");
    await input.press("Enter");
    await expect(
      page.getByRole("heading", { name: "Fictional mail 2" }),
    ).toBeVisible();
    await expect(page.getByText("Fictional entry notes")).toBeVisible();
    await page.getByRole("button", { name: "Back to results" }).click();
    await expect(input).toBeFocused();
    await page
      .getByRole("button", { name: "View Fictional mail 1", exact: true })
      .click();
    await expect(
      page.getByRole("heading", { name: "Fictional mail 1" }),
    ).toBeVisible();
  });
}
