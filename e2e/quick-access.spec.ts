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
    await page.getByLabel("PIN", { exact: true }).fill("123456");
    await page
      .getByRole("button", { name: "Authenticate", exact: true })
      .click();
    await page.getByRole("combobox").fill("mail");
    await expect(page.getByRole("option")).toHaveCount(20);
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
  });
}
