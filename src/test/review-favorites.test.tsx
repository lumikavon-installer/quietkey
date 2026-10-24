import { StrictMode } from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import { fictionalPassword, FixtureBridge } from "./fixture";

async function openFavorites(bridge: FixtureBridge) {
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
  await screen.findByRole("heading", { name: /All entries/ });
  await user.click(screen.getByRole("button", { name: "Favorites" }));
  await screen.findByRole("heading", { name: /Favorites/ });
  return user;
}

describe("favorites page review regressions", () => {
  it("intersects favorites with search, expiry and group filters", async () => {
    const bridge = new FixtureBridge();
    const base = bridge.snapshot.entries[0];
    bridge.snapshot.entries = [
      {
        ...base,
        id: "match",
        title: "Fictional expired favorite",
        notes: "needle",
        favorite: true,
        groupId: null,
        expiresAt: 1,
      },
      {
        ...base,
        id: "ordinary",
        title: "Fictional ordinary entry",
        notes: "needle",
        favorite: false,
        groupId: null,
        expiresAt: 1,
      },
      {
        ...base,
        id: "grouped",
        title: "Fictional grouped favorite",
        notes: "needle",
        favorite: true,
        groupId: "g1",
        expiresAt: null,
      },
      {
        ...base,
        id: "other",
        title: "Fictional other favorite",
        notes: "different",
        favorite: true,
        groupId: null,
        expiresAt: 1,
      },
    ];
    const user = await openFavorites(bridge);
    expect(
      screen.queryByRole("button", { name: /Fictional ordinary entry/ }),
    ).not.toBeInTheDocument();
    await user.type(
      screen.getByRole("textbox", { name: "Search entries" }),
      "NEEDLE",
    );
    expect(
      screen.queryByRole("button", { name: /Fictional other favorite/ }),
    ).not.toBeInTheDocument();
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Filter entries" }),
      "expired",
    );
    expect(
      screen.getByRole("button", { name: /Fictional expired favorite/ }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Fictional grouped favorite/ }),
    ).not.toBeInTheDocument();
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Filter entries" }),
      "ungrouped",
    );
    expect(
      screen.getByRole("button", { name: /Fictional expired favorite/ }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Fictional grouped favorite/ }),
    ).not.toBeInTheDocument();
  });

  it("clears details when the selected entry is removed from favorites", async () => {
    const bridge = new FixtureBridge();
    const base = { ...bridge.snapshot.entries[0], favorite: true };
    bridge.snapshot.entries = [
      base,
      { ...base, id: "e2", title: "Fictional second favorite" },
    ];
    const user = await openFavorites(bridge);
    await user.click(
      screen.getByRole("button", { name: /Fictional Mail reader/ }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Remove from favorites" }),
    );
    await waitFor(() =>
      expect(
        bridge.snapshot.entries.find((entry) => entry.id === "e1")?.favorite,
      ).toBe(false),
    );
    expect(
      screen.queryByRole("button", { name: /Fictional Mail reader/ }),
    ).not.toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.queryByRole("heading", { name: "Fictional Mail" }),
      ).not.toBeInTheDocument(),
    );
    expect(
      screen.queryByRole("button", { name: "Add to favorites" }),
    ).not.toBeInTheDocument();
  });

  it("makes the favorites empty-state creation action populate favorites", async () => {
    const bridge = new FixtureBridge();
    const user = await openFavorites(bridge);
    await user.click(
      screen.getByRole("button", { name: "Add your first entry" }),
    );
    await user.type(screen.getByLabelText("Title"), "Fictional first favorite");
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(
      bridge.snapshot.entries.find(
        (entry) => entry.title === "Fictional first favorite",
      )?.favorite,
    ).toBe(true);
    expect(
      screen.getByRole("button", { name: /Fictional first favorite/ }),
    ).toBeInTheDocument();
  });

  it("does not describe a filtered favorites collection as an empty vault", async () => {
    const bridge = new FixtureBridge();
    bridge.snapshot.entries[0].favorite = true;
    const user = await openFavorites(bridge);
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Filter entries" }),
      "expired",
    );
    expect(
      screen.queryByRole("button", { name: "Add your first entry" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(
        "Add a password or import a collection. Your vault is ready when you are.",
      ),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("combobox", { name: "Filter entries" }),
    ).toHaveValue("expired");
  });
});
