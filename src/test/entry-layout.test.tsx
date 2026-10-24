import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { FixtureBridge, fictionalPassword } from "./fixture";
async function open() {
  const bridge = new FixtureBridge(),
    user = userEvent.setup();
  bridge.snapshot.entries.push({
    ...bridge.snapshot.entries[0],
    id: "ungrouped",
    title: "Ungrouped fixture",
    groupId: null,
  });
  render(<App session={new VaultSession(bridge)} />);
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await screen.findByRole("table");
  return { bridge, user };
}
it("sidebar groups filter entries and view switch survives group navigation", async () => {
  const { user } = await open();
  const groups = screen.getByRole("group", { name: "Entry groups" });
  await user.click(within(groups).getByRole("button", { name: /Ungrouped/ }));
  expect(screen.getByRole("table")).toHaveTextContent("Ungrouped fixture");
  expect(screen.getByRole("table")).not.toHaveTextContent("Fictional Mail");
  await user.click(screen.getByRole("button", { name: "Grid" }));
  expect(screen.queryByRole("table")).toBeNull();
  await user.click(within(groups).getByRole("button", { name: /All groups/ }));
  expect(screen.getByRole("button", { name: "Grid" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await user.click(screen.getByRole("button", { name: "Table" }));
  expect(
    screen.getByRole("columnheader", { name: "Actions" }),
  ).toBeInTheDocument();
});
it("table actions edit and delete through a confirmation dialog", async () => {
  const { user, bridge } = await open();
  const row = screen
    .getByRole("button", { name: /Ungrouped fixture/ })
    .closest("tr")!;
  await user.click(within(row).getByRole("button", { name: "Edit" }));
  expect(
    await screen.findByRole("dialog", { name: "Edit entry" }),
  ).toBeInTheDocument();
  expect(screen.getByLabelText("Title")).toHaveValue("Ungrouped fixture");
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  expect(within(row).queryByRole("button", { name: "Delete" })).toBeNull();
  await user.click(within(row).getByRole("button", { name: "More" }));
  await user.click(screen.getByRole("menuitem", { name: "Delete" }));
  expect(bridge.snapshot.entries.some((e) => e.id === "ungrouped")).toBe(true);
  await user.click(screen.getByRole("button", { name: "Delete permanently" }));
  expect(bridge.snapshot.entries.some((e) => e.id === "ungrouped")).toBe(false);
});
it("removes the sidebar brand and opens entry details in a dismissible right drawer", async () => {
  const { user } = await open();
  expect(document.querySelector(".sidebar .brand")).toBeNull();
  const row = screen
    .getByRole("button", { name: /Ungrouped fixture/ })
    .closest("tr")!;
  const opener = within(row).getByRole("button", { name: "View" });
  await user.click(opener);
  const drawer = await screen.findByRole("dialog", { name: "Entry details" });
  expect(drawer).toHaveClass("modal-drawer");
  await within(drawer).findByRole("heading", { name: "Ungrouped fixture" });
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(opener).toHaveFocus();
  expect(document.querySelector(".app-shell")).not.toHaveAttribute("inert");
});

it("More supports keyboard dismissal and never deletes without confirmation", async () => {
  const { user, bridge } = await open();
  const row = screen
    .getByRole("button", { name: /Ungrouped fixture/ })
    .closest("tr")!;
  const more = within(row).getByRole("button", { name: "More" });
  more.focus();
  await user.keyboard("{ArrowDown}");
  expect(screen.getByRole("menuitem", { name: "Copy username" })).toHaveFocus();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(more).toHaveFocus();
  await user.click(more);
  await user.click(screen.getByRole("heading", { name: /All entries/ }));
  expect(screen.queryByRole("menu")).toBeNull();
  expect(bridge.calls).not.toContain("delete_entry");
});

it("shows successful copies for four seconds and restarts the deadline on another copy", async () => {
  const { bridge } = await open();
  const copy = screen.getAllByRole("button", { name: "Copy password" })[0];
  vi.useFakeTimers();
  try {
    await act(async () => fireEvent.click(copy));
    expect(screen.getByRole("status")).toHaveTextContent(
      "Password copied successfully.",
    );
    act(() => vi.advanceTimersByTime(3000));
    await act(async () => fireEvent.click(copy));
    act(() => vi.advanceTimersByTime(3999));
    expect(screen.getByRole("status")).toHaveClass("copy-success-toast");
    act(() => vi.advanceTimersByTime(1));
    expect(screen.queryByText("Password copied successfully.")).toBeNull();
    bridge.hooks.set("copy_secret", async () => {
      throw { code: "CLIPBOARD", message: "Clipboard unavailable" };
    });
    await act(async () => fireEvent.click(copy));
    expect(screen.queryByText("Password copied successfully.")).toBeNull();
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Clipboard unavailable",
    );
  } finally {
    vi.useRealTimers();
  }
});
it("new entry identifies the required title and optional fields", async () => {
  const { user } = await open();
  await user.click(screen.getByRole("button", { name: "＋ New entry" }));
  const dialog = screen.getByRole("dialog");
  expect(within(dialog).getByLabelText("Title")).toBeRequired();
  expect(within(dialog).getByLabelText("Password")).not.toBeRequired();
  expect(dialog.querySelectorAll(".field-requirement.required")).toHaveLength(
    1,
  );
  expect(dialog.querySelectorAll(".field-requirement.optional")).toHaveLength(
    6,
  );
});
