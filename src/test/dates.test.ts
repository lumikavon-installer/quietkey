import { describe, expect, it } from "vitest";
import { fromDateInput, passwordLength, toDateInput } from "../ui";
describe("local expiry and master-password characters", () => {
  it.each([
    "2026-01-01",
    "2026-03-08",
    "2026-11-01",
    "2028-02-29",
    "2026-12-31",
  ])("uses local end-of-day and round trips %s", (date) => {
    const value = fromDateInput(date)!;
    expect(toDateInput(value)).toBe(date);
    const local = new Date(value);
    expect([
      local.getHours(),
      local.getMinutes(),
      local.getSeconds(),
      local.getMilliseconds(),
    ]).toEqual([23, 59, 59, 999]);
    expect(toDateInput(value + 1)).not.toBe(date);
  });
  it("keeps an unset expiry null rather than epoch zero", () => {
    expect(fromDateInput("")).toBeNull();
    expect(toDateInput(null)).toBe("");
  });
  it("counts Unicode codepoints without trimming or normalizing", () => {
    expect(passwordLength("🔑".repeat(6))).toBe(6);
    expect(passwordLength("  " + "🔑".repeat(10))).toBe(12);
    expect(passwordLength("e\u0301")).toBe(2);
  });
});
