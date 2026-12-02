import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { FixtureBridge, fictionalPassword } from "./fixture";
async function open() {
  const bridge = new FixtureBridge(),
    user = userEvent.setup();
  bridge.snapshot.entries.push({
    ...bridge.snapshot.entries[0],
    id: "second",
    title: "Second fixture",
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
it("batch selection cancels safely and deletes once after confirmation", async () => {
  const { bridge, user } = await open();
  await user.click(
    screen.getByRole("checkbox", { name: "Select current page" }),
  );
  await user.click(screen.getByRole("button", { name: "Delete selected" }));
  expect(bridge.calls).not.toContain("delete_entries");
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  expect(bridge.snapshot.entries).toHaveLength(2);
  await user.click(screen.getByRole("button", { name: "Delete selected" }));
  await user.click(screen.getByRole("button", { name: "Delete permanently" }));
  expect(bridge.calls.filter((c) => c === "delete_entries")).toHaveLength(1);
  expect(bridge.snapshot.entries).toHaveLength(0);
});
it("grid selection carries into table view and clears without deleting", async () => {
  const { bridge, user } = await open();
  await user.click(screen.getByRole("button", { name: "Grid" }));
  await waitFor(() => expect(bridge.entryView).toBe("grid"));
  await user.click(
    screen.getByRole("checkbox", { name: "Select Fictional Mail" }),
  );
  expect(screen.getByText("1 selected")).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Table" }));
  await waitFor(() => expect(bridge.entryView).toBe("table"));
  expect(
    screen.getByRole("checkbox", { name: "Select Fictional Mail" }),
  ).toBeChecked();
  await user.click(screen.getByRole("button", { name: "Clear selection" }));
  expect(
    screen.getByRole("button", { name: "Delete selected" }),
  ).toBeDisabled();
  expect(bridge.calls).not.toContain("delete_entries");
});
it("details opens URL through native command and toasts only a successful copy", async () => {
  const { bridge, user } = await open();
  await user.click(screen.getAllByRole("button", { name: "View" })[0]);
  const dialog = screen.getByRole("dialog", { name: "Entry details" });
  await user.click(
    await within(dialog).findByRole("button", { name: "Open website" }),
  );
  expect(bridge.calls).toContain("open_entry_url");
  await user.click(
    within(dialog).getByRole("button", { name: "Copy password" }),
  );
  expect(await screen.findByText("Password copied successfully.")).toHaveClass(
    "copy-success-toast",
  );
});
it("details keeps copy failures visible without showing a success toast", async () => {
  const { bridge, user } = await open();
  bridge.hooks.set("copy_secret", async () => {
    throw { code: "CLIPBOARD", message: "Clipboard unavailable" };
  });
  await user.click(screen.getAllByRole("button", { name: "View" })[0]);
  const dialog = screen.getByRole("dialog", { name: "Entry details" });
  await user.click(
    await within(dialog).findByRole("button", { name: "Copy password" }),
  );
  expect(await within(dialog).findByRole("alert")).toHaveTextContent(
    "Clipboard unavailable",
  );
  expect(screen.queryByText("Password copied successfully.")).toBeNull();
});
it("row More menu offers username, URL copy and URL opening", async () => {
  const { bridge, user } = await open();
  const row = screen.getAllByRole("button", { name: "More" })[0];
  await user.click(row);
  await user.click(screen.getByRole("menuitem", { name: "Copy username" }));
  expect(bridge.calls).toContain("copy_secret");
  await user.click(row);
  await user.click(screen.getByRole("menuitem", { name: "Open website" }));
  expect(bridge.calls).toContain("open_entry_url");
});
it("proprietary export enforces password confirmation and import requests the export password", async () => {
  const { bridge, user } = await open();
  await user.click(screen.getByRole("button", { name: "Import" }));
  await user.click(
    screen.getByRole("button", { name: "Export QuietKey file" }),
  );
  await user.type(
    screen.getByLabelText("Export password"),
    "Fictional export pass!",
  );
  expect(
    screen.getByRole("button", { name: "Choose export location" }),
  ).toBeDisabled();
  await user.type(
    screen.getByLabelText("Confirm export password"),
    "Fictional export pass!",
  );
  await user.click(
    screen.getByRole("button", { name: "Choose export location" }),
  );
  expect(bridge.calls).toContain("export_collection");
  await user.selectOptions(screen.getByLabelText("File format"), "quietkey");
  expect(
    screen.getByRole("button", { name: "Choose local file" }),
  ).toBeDisabled();
  await user.type(
    screen.getByLabelText("Export password"),
    "Fictional export pass!",
  );
  await user.click(screen.getByRole("button", { name: "Choose local file" }));
  expect(
    await screen.findByRole("heading", { name: "Review your import" }),
  ).toBeInTheDocument();
});
