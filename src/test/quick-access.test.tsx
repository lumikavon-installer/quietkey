import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { QuickAccess } from "../QuickAccess";
import { FixtureBridge, deferred } from "./fixture";
import type { QuickSearchResult } from "../types";

function fixture() {
  const bridge = new FixtureBridge();
  bridge.hooks.set("quick_status", async () => ({
    visible: true,
    authenticated: false,
    exists: true,
  }));
  bridge.hooks.set("quick_authenticate", async () => null);
  bridge.hooks.set("quick_search", async (request) => ({
    entries: (request as { query: string }).query
      ? [
          {
            id: "one",
            title: "邮箱 [work]+.*",
            username: "user@example.invalid",
            url: "https://example.invalid",
            group: "工作",
          },
          {
            id: "two",
            title: "Second mail",
            username: "other",
            url: "",
            group: "",
          },
        ]
      : [],
    total: (request as { query: string }).query ? 2 : 0,
    theme: "light",
  }));
  bridge.hooks.set("quick_copy", async () => null);
  bridge.hooks.set("quick_window", async () => null);
  render(<QuickAccess bridge={bridge} />);
  return { bridge, user: userEvent.setup() };
}
async function authenticate(user: ReturnType<typeof userEvent.setup>) {
  await user.type(
    await screen.findByLabelText("Master password"),
    "Fictional quick password!",
  );
  await user.click(screen.getByRole("button", { name: "Authenticate" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}
it("authenticates before searching and copies the keyboard-selected result without reading a secret", async () => {
  const { bridge, user } = fixture();
  await screen.findByLabelText("Master password");
  expect(bridge.calls).not.toContain("quick_search");
  await authenticate(user);
  const input = screen.getByRole("combobox");
  expect(input).toHaveFocus();
  let copied: unknown;
  bridge.hooks.set("quick_copy", async (request) => {
    copied = request;
    return null;
  });
  await user.type(input, "邮箱 [work]+.*");
  await screen.findByRole("option", { name: /Second mail/ });
  await user.keyboard("{ArrowDown}{Enter}");
  expect(copied).toEqual({ entryId: "two", field: "password" });
  expect(
    await screen.findByText("Password copied. Clears after 30 seconds."),
  ).toBeInTheDocument();
  await user.keyboard("{ArrowUp}");
  await user.click(screen.getByRole("button", { name: "Copy website" }));
  expect(copied).toEqual({ entryId: "one", field: "url" });
  expect(bridge.calls).not.toContain("get_entry");
  expect(bridge.calls).not.toContain("unlock_vault");
});
it("clears results on reset and ignores pending results from the prior opening", async () => {
  const { bridge, user } = fixture();
  await authenticate(user);
  const pending = deferred<QuickSearchResult>();
  bridge.hooks.set("quick_search", () => pending.promise);
  await user.type(screen.getByRole("combobox"), "old");
  await waitFor(() => expect(bridge.calls).toContain("quick_search"));
  await act(async () => bridge.emit("quick-reset", null));
  await screen.findByLabelText("Master password");
  await act(async () =>
    pending.resolve({
      entries: [
        {
          id: "stale",
          title: "Stale result",
          username: "",
          url: "",
          group: "",
        },
      ],
      total: 1,
      theme: "light",
    }),
  );
  expect(screen.queryByText("Stale result")).toBeNull();
  expect(screen.getByRole("combobox", { hidden: true })).toHaveValue("");
});
it("gesture failure falls back to password and authentication errors keep search unavailable", async () => {
  const { bridge, user } = fixture();
  bridge.hooks.set("gesture_status", async () => ({
    enabled: true,
    configured: true,
    method: "gesture",
  }));
  bridge.hooks.set("quick_authenticate", async () => {
    throw { code: "GESTURE_AUTH", message: "Use master password" };
  });
  const group = await screen.findByRole("group", {
    name: "3 by 3 unlock pattern",
  });
  for (const n of [1, 2, 3, 6])
    fireEvent.click(within(group).getByRole("button", { name: `Point ${n}` }), {
      detail: 0,
    });
  await user.click(screen.getByRole("button", { name: "Confirm pattern" }));
  await screen.findByLabelText("Master password");
  expect(bridge.calls).not.toContain("quick_search");
});
it("Escape hides the independent window and clears its result selection", async () => {
  const { bridge, user } = fixture();
  await authenticate(user);
  await user.type(screen.getByRole("combobox"), "mail");
  await screen.findByRole("option", { name: /Second mail/ });
  let action: unknown;
  bridge.hooks.set("quick_window", async (request) => {
    action = request;
    return null;
  });
  await user.keyboard("{Escape}");
  expect(action).toEqual({ action: "hide" });
  expect(screen.queryByRole("option")).toBeNull();
});
it("runs all four selected-entry shortcuts throughout the search window", async () => {
  const { bridge, user } = fixture();
  const copied: unknown[] = [];
  const opened: unknown[] = [];
  bridge.hooks.set("quick_copy", async (request) => {
    copied.push(request);
    return null;
  });
  bridge.hooks.set("quick_open_url", async (request) => {
    opened.push(request);
    return null;
  });
  await authenticate(user);
  const input = screen.getByRole("combobox");
  await user.type(input, "mail");
  await screen.findByRole("option", { name: /Second mail/ });
  await user.keyboard("{Enter}");
  await user.keyboard("{Shift>}{Enter}{/Shift}");
  await user.keyboard("{Alt>}{Enter}{/Alt}");
  const open = screen.getByRole("button", { name: "Open website" });
  open.focus();
  await user.keyboard("{Control>}{Enter}{/Control}");
  await user.click(open);
  expect(copied).toEqual([
    { entryId: "one", field: "password" },
    { entryId: "one", field: "username" },
    { entryId: "one", field: "url" },
  ]);
  expect(opened).toEqual([{ id: "one" }, { id: "one" }]);
  await user.click(input);
  await user.keyboard("{ArrowDown}");
  expect(open).toBeDisabled();
  await user.keyboard("{Control>}{Enter}{/Control}");
  expect(opened).toHaveLength(2);
});
it("uses PIN for independent authentication and falls back to the master password on failure", async () => {
  const { bridge, user } = fixture();
  bridge.hooks.set("gesture_status", async () => ({
    enabled: false,
    pinEnabled: true,
    method: "pin",
  }));
  let request: unknown;
  bridge.hooks.set("quick_authenticate", async (value) => {
    request = value;
    throw { code: "PIN_AUTH", message: "Use master password" };
  });
  await user.type(await screen.findByLabelText("PIN"), "123456");
  await user.click(screen.getByRole("button", { name: "Authenticate" }));
  expect(request).toEqual({
    masterPassword: null,
    pattern: null,
    pin: "123456",
  });
  expect(await screen.findByLabelText("Master password")).toHaveFocus();
  expect(bridge.calls).not.toContain("quick_search");
});
