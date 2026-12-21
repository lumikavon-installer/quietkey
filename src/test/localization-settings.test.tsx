import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { App } from "../App";
import { applyPreferences } from "../desktop";
import { VaultSession } from "../session";
import { fictionalPassword, FixtureBridge } from "./fixture";
afterEach(() =>
  applyPreferences({
    autoStart: false,
    silentStart: false,
    closeToTray: true,
    language: "en",
    quickSearchShortcut: "Ctrl+Alt+K",
  }),
);
async function open(chinese = false) {
  applyPreferences({
    autoStart: false,
    silentStart: false,
    closeToTray: true,
    language: chinese ? "zh-CN" : "en",
    quickSearchShortcut: "Ctrl+Alt+K",
  });
  const bridge = new FixtureBridge(),
    user = userEvent.setup();
  const view = render(<App session={new VaultSession(bridge)} />);
  await user.type(
    await screen.findByLabelText(chinese ? "主密码" : "Master password"),
    fictionalPassword,
  );
  await user.click(
    screen.getByRole("button", {
      name: chinese ? "解锁密码库" : "Unlock vault",
    }),
  );
  await screen.findByRole("button", { name: chinese ? "设置" : "Settings" });
  return { user, bridge, ...view };
}
it("Chinese pages render translated headings, empty states and dialogs", async () => {
  const { user } = await open(true);
  for (const [nav, heading] of [
    ["收藏", "暂无收藏"],
    ["分组", "为每个条目找到归属。"],
    ["导入", "安全导入条目。"],
    ["备份", "保留一份安全备份。"],
    ["安全检查", "密码库安全检查。"],
    ["帮助与关于", "轻松使用密钥管家。"],
  ]) {
    await user.click(screen.getByRole("button", { name: nav }));
    await screen.findByRole("heading", { name: heading });
    const content = document.querySelector(".page-content")!;
    expect(content.textContent).not.toMatch(
      /Give everything|Import, with care|Keep a safe copy|security check|Make yourself|No favorites|Create encrypted backup/,
    );
  }
  await user.click(screen.getByRole("button", { name: "备份" }));
  await user.click(screen.getByRole("button", { name: "恢复备份" }));
  expect(
    await screen.findByRole("dialog", { name: "恢复加密备份" }),
  ).toHaveTextContent("当前密码库将被替换");
});
it("gesture dialog verifies password before drawing and switches methods without deleting enrollment", async () => {
  const { user, bridge } = await open();
  let method = "password",
    configured = false;
  bridge.hooks.set("gesture_status", async () => ({
    enabled: method === "gesture",
    configured,
    method,
  }));
  bridge.hooks.set("set_gesture", async () => {
    configured = true;
    method = "gesture";
    return null;
  });
  bridge.hooks.set("set_unlock_method", async (request) => {
    method = (request as { method: string }).method;
    return null;
  });
  await user.click(screen.getByRole("button", { name: "Settings" }));
  await user.click(screen.getByRole("tab", { name: "Unlock methods" }));
  await user.click(
    await screen.findByRole("button", { name: "Set up pattern" }),
  );
  let dialog = screen.getByRole("dialog");
  expect(within(dialog).queryByRole("group")).toBeNull();
  await user.type(
    within(dialog).getByLabelText("Current master password"),
    "wrong",
  );
  await user.click(within(dialog).getByRole("button", { name: "Continue" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent(
    "incorrect",
  );
  expect(within(dialog).queryByRole("group")).toBeNull();
  await user.clear(within(dialog).getByLabelText("Current master password"));
  await user.type(
    within(dialog).getByLabelText("Current master password"),
    fictionalPassword,
  );
  await user.click(within(dialog).getByRole("button", { name: "Continue" }));
  await within(dialog).findByRole("group");
  for (let repeat = 0; repeat < 2; repeat++) {
    for (const point of [1, 2, 3, 6])
      fireEvent.click(
        within(dialog).getByRole("button", { name: `Point ${point}` }),
        { detail: 0 },
      );
    await user.click(
      within(dialog).getByRole("button", { name: "Confirm pattern" }),
    );
  }
  await screen.findByText("Pattern saved.");
  expect(screen.queryByRole("dialog")).toBeNull();
  await user.selectOptions(
    screen.getByLabelText("Default unlock method"),
    "password",
  );
  expect(bridge.calls).not.toContain("remove_gesture");
  expect(method).toBe("password");
});
it("closing master password dialog discards all password fields", async () => {
  const { user } = await open(true);
  await user.click(screen.getByRole("button", { name: "设置" }));
  await user.click(screen.getByRole("tab", { name: "主密码" }));
  expect(screen.queryByLabelText("当前主密码")).toBeNull();
  await user.click(screen.getByRole("button", { name: "修改主密码" }));
  await user.type(screen.getByLabelText("当前主密码"), fictionalPassword);
  await user.click(screen.getByRole("button", { name: "关闭对话框" }));
  await user.click(screen.getByRole("button", { name: "修改主密码" }));
  expect(screen.getByLabelText("当前主密码")).toHaveValue("");
});
