import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { applyPreferences } from "../desktop";
import { FixtureBridge, fictionalPassword } from "./fixture";
afterEach(() =>
  applyPreferences({
    autoStart: false,
    silentStart: false,
    closeToTray: true,
    language: "en",
    quickSearchShortcut: "Ctrl+Alt+K",
  }),
);
async function open() {
  const bridge = new FixtureBridge(),
    session = new VaultSession(bridge),
    user = userEvent.setup();
  render(<App session={session} />);
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await screen.findByRole("button", { name: "Settings" });
  return { bridge, session, user };
}
it("Ctrl P searches from any page and opens a result", async () => {
  const { user } = await open();
  await user.click(screen.getByRole("button", { name: "Settings" }));
  fireEvent.keyDown(window, { key: "p", ctrlKey: true });
  const dialog = await screen.findByRole("dialog", { name: "Quick search" });
  expect(within(dialog).getByRole("textbox")).toHaveFocus();
  expect(dialog.children).toHaveLength(1);
  await user.type(within(dialog).getByRole("textbox"), "Mail");
  expect(within(dialog).getByText("Fictional Mail")).toBeInTheDocument();
  fireEvent.keyDown(within(dialog).getByRole("textbox"), { key: "Enter" });
  await screen.findByRole("button", { name: "Reveal password" });
  expect(
    screen.queryByRole("dialog", { name: "Quick search" }),
  ).not.toBeInTheDocument();
  expect(screen.getByRole("dialog", { name: "Entry details" })).toHaveClass(
    "modal-drawer",
  );
});
it("Ctrl P focuses only the search box and Escape dismisses it", async () => {
  const { user } = await open();
  await user.keyboard("{Control>}p{/Control}");
  const dialog = await screen.findByRole("dialog", { name: "Quick search" });
  expect(within(dialog).getByRole("textbox")).toHaveFocus();
  expect(dialog.children).toHaveLength(1);
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});
it("wrong pattern falls back to master password", async () => {
  const bridge = new FixtureBridge(),
    user = userEvent.setup();
  bridge.hooks.set("gesture_status", async () => ({ enabled: true }));
  bridge.hooks.set("unlock_gesture", async () => {
    throw { code: "GESTURE_AUTH", message: "Wrong pattern" };
  });
  render(<App session={new VaultSession(bridge)} />);
  const group = await screen.findByRole("group", {
    name: "3 by 3 unlock pattern",
  });
  for (const n of [1, 2, 3, 6])
    fireEvent.click(within(group).getByRole("button", { name: `Point ${n}` }), {
      detail: 0,
    });
  await user.click(screen.getByRole("button", { name: "Confirm pattern" }));
  expect(await screen.findByLabelText("Master password")).toBeInTheDocument();
  expect(screen.getByRole("alert")).toHaveTextContent("Incorrect pattern");
});
it("desktop preferences persist language without discarding other options", async () => {
  const { user, bridge } = await open();
  let saved: unknown;
  bridge.hooks.set("update_preferences", async (request) => {
    saved = request;
    return {
      ...bridge.preferences,
      ...(request as { changes: object }).changes,
    };
  });
  await user.click(screen.getByRole("button", { name: "Settings" }));
  await user.selectOptions(screen.getByLabelText("Language"), "zh-CN");
  await user.click(
    screen.getByRole("checkbox", { name: "Start silently in the tray" }),
  );
  await user.click(screen.getByRole("button", { name: "Save settings" }));
  await waitFor(() =>
    expect(saved).toEqual({
      changes: { silentStart: true, language: "zh-CN" },
    }),
  );
  expect(
    await screen.findByRole("button", { name: /全部条目/ }),
  ).toBeInTheDocument();
});
it("configuration sync updates clean preferences while preserving a dirty shortcut draft", async () => {
  const { user, bridge } = await open();
  const requests: unknown[] = [];
  bridge.hooks.set("config_sync", async (request) => {
    requests.push(request);
    return {
      registered: true,
      enabled: true,
      auto_sync: false,
      manager_auto_sync: false,
      last_synced_at: null,
      error_code: "AGENT_UNAVAILABLE",
      running: false,
    };
  });
  await user.click(screen.getByRole("button", { name: "Settings" }));
  await user.click(screen.getByRole("tab", { name: "Sync" }));
  expect(await screen.findByText("AGENT_UNAVAILABLE")).toBeInTheDocument();
  await user.click(screen.getByRole("tab", { name: "General" }));
  const next = {
    autoStart: true,
    silentStart: true,
    closeToTray: true,
    language: "en" as const,
    quickSearchShortcut: "Ctrl+Alt+J",
  };
  await act(async () => applyPreferences(next));
  expect(screen.getByLabelText("Quick search shortcut")).toHaveValue(
    "Ctrl+Alt+J",
  );
  fireEvent.change(screen.getByLabelText("Quick search shortcut"), {
    target: { value: "Ctrl+Shift+M" },
  });
  await act(async () => {
    bridge.preferences = {
      ...next,
      silentStart: false,
      quickSearchShortcut: "Ctrl+Alt+L",
    };
    applyPreferences(bridge.preferences);
  });
  expect(screen.getByLabelText("Quick search shortcut")).toHaveValue(
    "Ctrl+Shift+M",
  );
  await user.click(screen.getByRole("tab", { name: "Sync" }));
  await user.click(screen.getByRole("button", { name: "Sync now" }));
  await user.click(
    screen.getByRole("checkbox", { name: "Participate in automatic sync" }),
  );
  expect(requests).toContainEqual({ action: "run", enabled: undefined });
  expect(requests).toContainEqual({ action: "auto", enabled: true });
  await user.click(screen.getByRole("tab", { name: "General" }));
  await user.click(screen.getByRole("button", { name: "Save settings" }));
  expect(
    screen.getByRole("checkbox", { name: "Start silently in the tray" }),
  ).not.toBeChecked();
  expect(
    screen.getByRole("checkbox", { name: "Start at login" }),
  ).toBeChecked();
});
it("native updates refresh the unlocked snapshot, and lock removes quick search", async () => {
  const { bridge, session } = await open();
  bridge.snapshot = { ...bridge.snapshot, name: "Updated over socket" };
  await act(async () => bridge.emit("vault-updated", null));
  await waitFor(() =>
    expect(session.getState().snapshot?.name).toBe("Updated over socket"),
  );
  fireEvent.keyDown(window, { key: "p", ctrlKey: true });
  await screen.findByRole("dialog");
  await act(async () => bridge.emit("vault-locked", { reason: "socket" }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});
it("records a quick search shortcut and preserves the saved value when registration fails", async () => {
  const { user, bridge } = await open();
  let saved: unknown;
  bridge.hooks.set("update_preferences", async (request) => {
    saved = request;
    return {
      ...bridge.preferences,
      ...(request as { changes: object }).changes,
    };
  });
  await user.click(screen.getByRole("button", { name: "Settings" }));
  const shortcut = screen.getByLabelText("Quick search shortcut");
  fireEvent.keyDown(shortcut, {
    key: "p",
    code: "KeyP",
    ctrlKey: true,
    shiftKey: true,
  });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(shortcut).toHaveValue("Ctrl+Shift+P");
  fireEvent.keyDown(shortcut, {
    key: "j",
    code: "KeyJ",
    ctrlKey: true,
    altKey: true,
  });
  expect(shortcut).toHaveValue("Ctrl+Alt+J");
  await user.click(screen.getByRole("button", { name: "Save settings" }));
  expect(saved).toMatchObject({
    changes: { quickSearchShortcut: "Ctrl+Alt+J" },
  });
  bridge.hooks.set("update_preferences", async () => {
    throw { code: "SHORTCUT_UNAVAILABLE", message: "Shortcut unavailable" };
  });
  fireEvent.keyDown(shortcut, {
    key: "x",
    code: "KeyX",
    ctrlKey: true,
    altKey: true,
  });
  await user.click(screen.getByRole("button", { name: "Save settings" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Shortcut unavailable",
  );
});
