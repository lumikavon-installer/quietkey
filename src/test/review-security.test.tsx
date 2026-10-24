import { StrictMode } from "react";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type { SecurityReport, Snapshot } from "../types";
import { Security } from "../views/Tools";
import {
  deferred,
  fictionalPassword,
  FixtureBridge,
  makeSnapshot,
} from "./fixture";

const emptyReport = (): SecurityReport => ({
  weak: [],
  reused: [],
  expired: [],
  old: [],
});
function mountSecurity(
  bridge = new FixtureBridge(),
  snapshot = makeSnapshot(),
) {
  bridge.unlocked = true;
  const session = new VaultSession(bridge);
  const onEntry = vi.fn();
  const view = (next: Snapshot) => (
    <StrictMode>
      <Security session={session} snapshot={next} onEntry={onEntry} />
    </StrictMode>
  );
  const rendered = render(view(snapshot));
  return {
    bridge,
    session,
    onEntry,
    user: userEvent.setup(),
    rerender: (next: Snapshot) => rendered.rerender(view(next)),
  };
}
async function openSecurity(bridge = new FixtureBridge()) {
  const session = new VaultSession(bridge);
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  await user.type(
    await screen.findByLabelText("Master password"),
    fictionalPassword,
  );
  await user.click(screen.getByRole("button", { name: "Unlock vault" }));
  await user.click(
    await screen.findByRole("button", { name: "Security check" }),
  );
  return { bridge, session, user };
}

describe("independent security page review", () => {
  it("finishes a delayed StrictMode read and renders all four categories without secret reads", async () => {
    const bridge = new FixtureBridge();
    const pending = deferred<SecurityReport>();
    bridge.hooks.set("security_report", () => pending.promise);
    const { user, onEntry } = mountSecurity(bridge);
    expect(screen.getByRole("status")).toHaveTextContent(
      "Checking your vault…",
    );
    expect(screen.queryByText("Looking good here")).not.toBeInTheDocument();
    await act(async () =>
      pending.resolve({
        weak: ["e1"],
        reused: ["e1"],
        expired: ["e1"],
        old: ["e1"],
      }),
    );
    for (const label of [
      "Weak passwords",
      "Reused passwords",
      "Expired entries",
      "Older passwords",
    ]) {
      await user.click(screen.getByRole("button", { name: `1 ${label}` }));
      expect(screen.getByRole("heading", { name: label })).toBeInTheDocument();
      expect(screen.getByText("Fictional Mail")).toBeInTheDocument();
      await user.click(screen.getByRole("button", { name: "Review entry" }));
      expect(onEntry).toHaveBeenLastCalledWith("e1");
    }
    expect(screen.getByText(/Age alone does not mean/)).toBeInTheDocument();
    expect(bridge.calls).not.toContain("get_entry");
    expect(
      screen.queryByText("FictionalEntryOnly!2026"),
    ).not.toBeInTheDocument();
    expect(screen.queryByText("Checking your vault…")).not.toBeInTheDocument();
  });

  it("shows honest empty results for every category and for an empty vault", async () => {
    const bridge = new FixtureBridge();
    bridge.hooks.set("security_report", async () => emptyReport());
    const { user } = mountSecurity(bridge, { ...makeSnapshot(), entries: [] });
    for (const label of [
      "Weak passwords",
      "Reused passwords",
      "Expired entries",
      "Older passwords",
    ]) {
      await user.click(
        await screen.findByRole("button", { name: `0 ${label}` }),
      );
      expect(
        screen.getByRole("heading", { name: "Looking good here" }),
      ).toBeInTheDocument();
      expect(
        screen.queryByRole("button", { name: "Review entry" }),
      ).not.toBeInTheDocument();
    }
  });

  it("refreshes after revision changes and rejects an older success or error", async () => {
    const bridge = new FixtureBridge();
    const stale = deferred<SecurityReport>();
    const staleError = deferred<SecurityReport>();
    const fresh = deferred<SecurityReport>();
    let reads = 0;
    bridge.hooks.set("security_report", () =>
      ++reads === 1
        ? stale.promise
        : reads === 2
          ? staleError.promise
          : fresh.promise,
    );
    const { rerender } = mountSecurity(bridge);
    const next = { ...makeSnapshot(), revision: 2, entries: [] };
    rerender(next);
    expect(screen.getByText("Checking your vault…")).toBeInTheDocument();
    await act(async () => fresh.resolve(emptyReport()));
    await screen.findByRole("button", { name: "0 Weak passwords" });
    await act(async () => {
      stale.resolve({ ...emptyReport(), weak: ["e1"] });
      staleError.reject({
        code: "UNAVAILABLE",
        message: "Fictional stale report failure",
      });
    });
    expect(
      screen.getByRole("button", { name: "0 Weak passwords" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(reads).toBe(3);
  });

  it("replaces a rendered report with loading when data changes", async () => {
    const bridge = new FixtureBridge();
    const { rerender } = mountSecurity(bridge);
    await screen.findByRole("button", { name: "1 Weak passwords" });
    const pending = deferred<SecurityReport>();
    bridge.hooks.set("security_report", () => pending.promise);
    rerender({ ...makeSnapshot(), revision: 2, entries: [] });
    expect(screen.getByRole("status")).toHaveTextContent(
      "Checking your vault…",
    );
    expect(screen.queryByText("Fictional Mail")).not.toBeInTheDocument();
    await act(async () => pending.resolve(emptyReport()));
    await screen.findByRole("button", { name: "0 Weak passwords" });
  });

  it("bounds security rows to 100 and resets pagination after switching category", async () => {
    const bridge = new FixtureBridge();
    const snapshot = makeSnapshot();
    snapshot.entries = Array.from({ length: 205 }, (_, i) => ({
      ...snapshot.entries[0],
      id: `fictional-${i}`,
      title: `Fictional security ${i}`,
    }));
    bridge.hooks.set("security_report", async () => ({
      ...emptyReport(),
      weak: snapshot.entries.map((e) => e.id),
      reused: ["fictional-0"],
    }));
    const { user, onEntry } = mountSecurity(bridge, snapshot);
    await screen.findByRole("button", { name: "205 Weak passwords" });
    expect(
      screen.getAllByRole("button", { name: "Review entry" }),
    ).toHaveLength(100);
    expect(screen.getByRole("button", { name: "Previous" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Next" }));
    expect(
      screen.getAllByRole("button", { name: "Review entry" }),
    ).toHaveLength(5);
    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
    await user.click(
      screen.getAllByRole("button", { name: "Review entry" })[0],
    );
    expect(onEntry).toHaveBeenLastCalledWith("fictional-200");
    await user.click(
      screen.getByRole("button", { name: "1 Reused passwords" }),
    );
    await user.click(
      screen.getByRole("button", { name: "205 Weak passwords" }),
    );
    expect(screen.getByText("Page 1")).toBeInTheDocument();
  });

  it("opens the selected entry in the App and refreshes after saving it", async () => {
    const bridge = new FixtureBridge();
    bridge.hooks.set("security_report", async () => ({
      ...emptyReport(),
      weak: bridge.snapshot.revision === 1 ? ["e1"] : [],
    }));
    const { user } = await openSecurity(bridge);
    await user.click(
      await screen.findByRole("button", { name: "Review entry" }),
    );
    await user.click(await screen.findByRole("button", { name: "Edit entry" }));
    await user.clear(screen.getByLabelText("Password"));
    await user.type(
      screen.getByLabelText("Password"),
      "FictionalNewStrongPassword!2026",
    );
    await user.click(screen.getByRole("button", { name: "Save entry" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Edit entry" }),
      ).not.toBeInTheDocument(),
    );
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Security check" }));
    await screen.findByRole("button", { name: "0 Weak passwords" });
    expect(bridge.calls).toContain("get_entry");
    expect(bridge.calls).toContain("save_entry");
  });

  it("shows a report failure without a false clean result and recovers after reopening", async () => {
    const bridge = new FixtureBridge();
    bridge.hooks.set("security_report", async () => {
      throw { code: "UNAVAILABLE", message: "Fictional report unavailable" };
    });
    const { user } = await openSecurity(bridge);
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Fictional report unavailable",
    );
    expect(screen.queryByText("Checking your vault…")).not.toBeInTheDocument();
    expect(screen.queryByText("Looking good here")).not.toBeInTheDocument();
    bridge.hooks.set("security_report", async () => emptyReport());
    await user.click(screen.getByRole("button", { name: "Help & about" }));
    await user.click(screen.getByRole("button", { name: "Security check" }));
    await screen.findByRole("button", { name: "0 Weak passwords" });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("drops pending report metadata after locking and unlocking", async () => {
    const bridge = new FixtureBridge();
    const pending = deferred<SecurityReport>();
    bridge.hooks.set("security_report", () => pending.promise);
    const { user } = await openSecurity(bridge);
    await act(async () => bridge.emit("vault-locked", { reason: "idle" }));
    expect(screen.queryByText("Checking your vault…")).not.toBeInTheDocument();
    bridge.hooks.set("security_report", async () => emptyReport());
    await user.type(
      await screen.findByLabelText("Master password"),
      fictionalPassword,
    );
    await user.click(screen.getByRole("button", { name: "Unlock vault" }));
    await user.click(
      await screen.findByRole("button", { name: "Security check" }),
    );
    await screen.findByRole("button", { name: "0 Weak passwords" });
    await act(async () => pending.resolve({ ...emptyReport(), weak: ["e1"] }));
    expect(
      screen.getByRole("button", { name: "0 Weak passwords" }),
    ).toBeInTheDocument();
  });

  it("ends loading after a current-session CANCELLED report instead of displaying a permanent spinner", async () => {
    const bridge = new FixtureBridge();
    bridge.hooks.set("security_report", async () => {
      throw { code: "CANCELLED", message: "Fictional generation interruption" };
    });
    const { session, user } = await openSecurity(bridge);
    expect(
      await screen.findByText(
        "The operation was interrupted or its selection expired. Reopen the view and try again.",
      ),
    ).toBeInTheDocument();
    expect(session.getState().phase).toBe("unlocked");
    expect(screen.queryByText("Looking good here")).not.toBeInTheDocument();
    expect(screen.queryByText("Checking your vault…")).not.toBeInTheDocument();
    bridge.hooks.delete("security_report");
    await user.click(
      screen.getByRole("button", { name: "Retry security check" }),
    );
    await screen.findByRole("button", { name: "1 Weak passwords" });
  });
});
