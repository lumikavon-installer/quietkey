import { StrictMode } from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { fictionalPassword, FixtureBridge } from "./fixture";

async function openGroups(bridge = new FixtureBridge()) {
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App session={new VaultSession(bridge)} />
    </StrictMode>,
  );
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await user.click(await screen.findByRole("button", { name: "Groups" }));
  return { user, bridge };
}

describe("groups page review", () => {
  it("keeps an entry created inside a group in that group", async () => {
    const { user, bridge } = await openGroups();
    await user.click(screen.getByRole("button", { name: "Personal" }));
    await user.click(screen.getByRole("button", { name: "＋ New entry" }));
    await user.type(
      screen.getByLabelText("Title"),
      "Fictional group-local entry",
    );
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(
      bridge.snapshot.entries.find(
        (e) => e.title === "Fictional group-local entry",
      )?.groupId,
    ).toBe("g1");
    expect(
      screen.getByRole("button", { name: /Fictional group-local entry/ }),
    ).toBeInTheDocument();
  });

  it("does not carry a failed rename error into an unrelated new-group dialog", async () => {
    const { user, bridge } = await openGroups();
    bridge.hooks.set("save_group", async () => {
      throw {
        code: "VALIDATION",
        message: "A group with this name already exists.",
      };
    });
    await user.click(screen.getByRole("button", { name: "Rename" }));
    await user.clear(screen.getByLabelText("Group name"));
    await user.type(
      screen.getByLabelText("Group name"),
      "Existing fictional group",
    );
    await user.click(screen.getByRole("button", { name: "Save group" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "already exists",
    );
    await user.click(screen.getByRole("button", { name: "Close dialog" }));
    await user.click(screen.getByRole("button", { name: "＋ New group" }));
    expect(
      within(screen.getByRole("dialog", { name: "New group" })).queryByRole(
        "alert",
      ),
    ).not.toBeInTheDocument();
  });

  it("counts exact group membership and keeps every entry after deleting a populated group", async () => {
    const bridge = new FixtureBridge();
    bridge.snapshot.groups.push({ id: "g2", name: "Work" });
    const original = bridge.snapshot.entries[0];
    bridge.snapshot.entries.push(
      { ...original, id: "e2", title: "Fictional Work", groupId: "g2" },
      { ...original, id: "e3", title: "Fictional Ungrouped", groupId: null },
    );
    const before = structuredClone(bridge.snapshot.entries);
    const { user } = await openGroups(bridge);
    const personal = screen
      .getByRole("button", { name: "Personal" })
      .closest("article")!;
    expect(within(personal).getByText("1 entries")).toBeInTheDocument();
    await user.click(
      within(personal).getByRole("button", { name: "Delete group" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Delete group, keep entries" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(bridge.snapshot.entries).toEqual(
      before.map((entry) =>
        entry.groupId === "g1" ? { ...entry, groupId: null } : entry,
      ),
    );
    expect(bridge.passwords.get("e1")).toBe("FictionalEntryOnly!2026");
    await user.click(screen.getByRole("button", { name: /All entries/ }));
    await user.selectOptions(
      screen.getByLabelText("Filter entries"),
      "ungrouped",
    );
    expect(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Fictional Ungrouped reader/ }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Fictional Work reader/ }),
    ).not.toBeInTheDocument();
  });
});
