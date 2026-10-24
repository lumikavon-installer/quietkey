import { StrictMode } from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { fictionalPassword, FixtureBridge } from "./fixture";

async function open(bridge = new FixtureBridge()) {
  const session = new VaultSession(bridge);
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  const user = userEvent.setup();
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await screen.findByRole("heading", { name: /All entries/ });
  return { user, bridge };
}

describe("entries page review", () => {
  it("keeps a new entry in the group from which creation started", async () => {
    const { user, bridge } = await open();
    await user.click(screen.getByRole("button", { name: "Groups" }));
    await user.click(screen.getByRole("button", { name: "Personal" }));
    await user.click(screen.getByRole("button", { name: "＋ New entry" }));
    await user.type(
      screen.getByLabelText("Title"),
      "Fictional grouped addition",
    );
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(
      bridge.snapshot.entries.find(
        (e) => e.title === "Fictional grouped addition",
      )?.groupId,
    ).toBe("g1");
    expect(
      screen.getByRole("button", { name: /Fictional grouped addition/ }),
    ).toBeInTheDocument();
  });

  it("does not describe a filtered populated vault as awaiting its first entry", async () => {
    const { user } = await open();
    await user.selectOptions(
      screen.getByLabelText("Filter entries"),
      "expired",
    );
    expect(
      screen.queryByRole("region", { name: "Entries" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Add your first entry" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: /No matching entries/ }),
    ).toBeInTheDocument();
  });

  it("clears details when their entry is excluded by a new search", async () => {
    const bridge = new FixtureBridge();
    bridge.snapshot.entries.push({
      ...bridge.snapshot.entries[0],
      id: "e2",
      title: "Fictional Banking",
      username: "banker@example.invalid",
    });
    const { user } = await open(bridge);
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await screen.findByRole("heading", { name: "Fictional Mail" });
    await user.keyboard("{Escape}");
    await user.type(
      screen.getByRole("textbox", { name: "Search entries" }),
      "Banking",
    );
    expect(
      screen.getByRole("button", { name: /Fictional Banking banker/ }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("heading", { name: "Fictional Mail" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Delete entry" }),
    ).not.toBeInTheDocument();
  });

  it("allows the documented vault-lock shortcut while an entry editor has focus", async () => {
    const { user, bridge } = await open();
    await user.click(screen.getByRole("button", { name: "＋ New entry" }));
    await user.click(screen.getByLabelText("Title"));
    await user.keyboard("{Control>}l{/Control}");
    expect(bridge.calls).toContain("lock_vault");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("pages all rows, resets after searching notes, and sorts across the whole collection", async () => {
    const bridge = new FixtureBridge();
    const base = bridge.snapshot.entries[0];
    bridge.snapshot.entries = Array.from({ length: 101 }, (_, i) => ({
      ...base,
      id: `fictional-${i}`,
      title: `Fictional item ${String(i).padStart(3, "0")}`,
      username: `user-${String(100 - i).padStart(3, "0")}`,
      notes: i === 100 ? "Unique note needle" : "Ordinary fictional note",
      updatedAt: i + 1000,
    }));
    const { user } = await open(bridge);
    const region = () =>
      within(screen.getByRole("region", { name: "Entries" }));
    expect(region().getAllByRole("row")).toHaveLength(101);
    expect(region().getByRole("button", { name: "Previous" })).toBeDisabled();
    await user.click(region().getByRole("button", { name: "Next" }));
    expect(screen.getByText("Page 2 of 2")).toBeInTheDocument();
    expect(region().getAllByRole("row")).toHaveLength(2);
    expect(
      region().getByRole("button", { name: /Fictional item 100/ }),
    ).toBeInTheDocument();
    expect(region().getByRole("button", { name: "Next" })).toBeDisabled();
    await user.type(
      screen.getByRole("textbox", { name: "Search entries" }),
      "unique NOTE needle",
    );
    expect(screen.getByText("Page 1 of 1")).toBeInTheDocument();
    expect(
      region().getByRole("button", { name: /Fictional item 100/ }),
    ).toBeInTheDocument();
    await user.clear(screen.getByRole("textbox", { name: "Search entries" }));
    await user.selectOptions(screen.getByLabelText("Sort entries"), "updated");
    expect(region().getAllByRole("button")[0]).toHaveAccessibleName(
      /Fictional item 100/,
    );
    await user.selectOptions(screen.getByLabelText("Sort entries"), "username");
    expect(region().getAllByRole("button")[0]).toHaveAccessibleName(
      /Fictional item 100 user-000/,
    );
  });
});
