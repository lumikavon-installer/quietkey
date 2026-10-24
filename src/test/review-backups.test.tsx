import { StrictMode } from "react";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../App";
import { VaultSession } from "../session";
import type {
  BackupReceipt,
  CommandMap,
  SelectedFile,
  Snapshot,
} from "../types";
import {
  deferred,
  fictionalPassword,
  FixtureBridge,
  makeSnapshot,
} from "./fixture";

async function backups() {
  const bridge = new FixtureBridge();
  const session = new VaultSession(bridge);
  await session.initialize();
  await session.authenticate("unlock_vault", fictionalPassword);
  const user = userEvent.setup();
  render(
    <StrictMode>
      <App session={session} />
    </StrictMode>,
  );
  await user.click(screen.getByRole("button", { name: "Backups" }));
  return { bridge, session, user };
}

async function chooseRestore(ctx: Awaited<ReturnType<typeof backups>>) {
  await ctx.user.click(screen.getByRole("button", { name: "Restore backup" }));
  await ctx.user.click(
    screen.getByRole("button", { name: "Choose encrypted backup" }),
  );
  return screen.findByLabelText("Backup master password");
}

const confirmation = "I understand this replaces the current vault.";
const receipt: BackupReceipt = {
  path: "/fictional/private archive/backup.qkv",
  createdAt: 1710000000000,
};

describe("backups page review (fictional IPC, no native GUI)", () => {
  it("shows a receipt only after completion and suppresses repeated backup clicks", async () => {
    const ctx = await backups();
    const pending = deferred<BackupReceipt | null>();
    ctx.bridge.hooks.set("backup_vault", () => pending.promise);
    const create = screen.getByRole("button", {
      name: "Create encrypted backup",
    });
    await ctx.user.dblClick(create);
    expect(ctx.bridge.calls.filter((c) => c === "backup_vault")).toHaveLength(
      1,
    );
    expect(screen.getByRole("button", { name: "Saving…" })).toBeDisabled();
    expect(screen.queryByText(/Backup saved at/)).not.toBeInTheDocument();
    await act(async () => pending.resolve(receipt));
    expect(screen.getByText(receipt.path)).toBeInTheDocument();
    expect(screen.getByText(/Backup saved at/)).toHaveAttribute(
      "role",
      "status",
    );
    expect(create).toBeEnabled();
  });

  it("treats an initially cancelled save dialog as no success and no error", async () => {
    const ctx = await backups();
    ctx.bridge.hooks.set("backup_vault", async () => null);
    await ctx.user.click(
      screen.getByRole("button", { name: "Create encrypted backup" }),
    );
    expect(screen.queryByText(/Backup saved at/)).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(ctx.session.getState()).toMatchObject({
      phase: "unlocked",
      notice: null,
    });
    expect(
      screen.getByRole("button", { name: "Create encrypted backup" }),
    ).toBeEnabled();
  });

  it("does not present the previous success as the result of a failed repeat backup", async () => {
    const ctx = await backups();
    ctx.bridge.hooks.set("backup_vault", async () => receipt);
    await ctx.user.click(
      screen.getByRole("button", { name: "Create encrypted backup" }),
    );
    expect(screen.getByText(receipt.path)).toBeInTheDocument();
    ctx.bridge.hooks.set("backup_vault", async () => {
      throw {
        code: "BACKUP_UNCERTAIN",
        message:
          "Latest backup durability is unconfirmed; verify the destination before retrying.",
      };
    });
    await ctx.user.click(
      screen.getByRole("button", { name: "Create encrypted backup" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "durability is unconfirmed",
    );
    expect(ctx.session.getState().phase).toBe("unlocked");
    // The old receipt can be retained as explicitly labelled history, but the
    // current action must not still announce the unqualified success message.
    expect(screen.queryByText(/Backup saved at/)).not.toBeInTheDocument();
  });

  it("cancels a restore chooser quietly and clears local credentials on closing", async () => {
    const ctx = await backups();
    ctx.bridge.hooks.set("choose_restore_file", async () => null);
    await ctx.user.click(
      screen.getByRole("button", { name: "Restore backup" }),
    );
    await ctx.user.click(
      screen.getByRole("button", { name: "Choose encrypted backup" }),
    );
    expect(
      screen.getByRole("button", { name: "Restore vault" }),
    ).toBeDisabled();
    expect(
      screen.queryByLabelText("Backup master password"),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    ctx.bridge.hooks.delete("choose_restore_file");
    await ctx.user.click(
      screen.getByRole("button", { name: "Choose encrypted backup" }),
    );
    await ctx.user.type(
      await screen.findByLabelText("Backup master password"),
      "Fictional discarded password",
    );
    await ctx.user.click(screen.getByLabelText(confirmation));
    await ctx.user.click(screen.getByRole("button", { name: "Cancel" }));
    await ctx.user.click(
      screen.getByRole("button", { name: "Restore backup" }),
    );
    expect(
      screen.getByRole("button", { name: "Choose encrypted backup" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText("Backup master password"),
    ).not.toBeInTheDocument();
    expect(ctx.bridge.calls).not.toContain("restore_vault");
  });

  it("requires password and confirmation and resets both when selecting another backup", async () => {
    const ctx = await backups();
    const password = await chooseRestore(ctx);
    const submit = screen.getByRole("button", { name: "Restore vault" });
    expect(submit).toBeDisabled();
    await ctx.user.click(screen.getByLabelText(confirmation));
    expect(submit).toBeDisabled();
    await ctx.user.type(password, fictionalPassword);
    expect(submit).toBeEnabled();
    ctx.bridge.hooks.set(
      "choose_restore_file",
      async () =>
        ({
          selectionId: "fictional-second",
          name: "second.qkv",
        }) satisfies SelectedFile,
    );
    await ctx.user.click(
      screen.getByRole("button", { name: "Selected: fictional-backup.qkv" }),
    );
    expect(
      screen.getByRole("button", { name: "Selected: second.qkv" }),
    ).toBeInTheDocument();
    expect(password).toHaveValue("");
    expect(screen.getByLabelText(confirmation)).not.toBeChecked();
    expect(submit).toBeDisabled();
    expect(ctx.bridge.calls).not.toContain("restore_vault");
  });

  it("keeps the selected file after wrong password and sends corrected Unicode/spaces unchanged", async () => {
    const ctx = await backups();
    const password = await chooseRestore(ctx);
    const requests: CommandMap["restore_vault"]["request"][] = [];
    const exactPassword = "  🔑 fictional backup 密码  ";
    ctx.bridge.hooks.set("restore_vault", async (request) => {
      const typed = request as CommandMap["restore_vault"]["request"];
      requests.push(typed);
      if (typed.masterPassword !== exactPassword)
        throw {
          code: "AUTH_FAILED",
          message: "Fictional backup password incorrect.",
        };
      return { ...makeSnapshot(), name: "Restored fictional copy" };
    });
    await ctx.user.type(password, "Fictional wrong password");
    await ctx.user.click(screen.getByLabelText(confirmation));
    await ctx.user.click(screen.getByRole("button", { name: "Restore vault" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("incorrect");
    expect(
      screen.getByRole("button", { name: "Selected: fictional-backup.qkv" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(confirmation)).toBeChecked();
    await ctx.user.clear(password);
    await ctx.user.type(password, exactPassword);
    await ctx.user.click(screen.getByRole("button", { name: "Restore vault" }));
    await screen.findByText("Restored fictional copy");
    expect(requests[1]).toEqual({
      selectionId: "fictional-backup",
      masterPassword: exactPassword,
    });
    expect(
      ctx.bridge.calls.filter((c) => c === "choose_restore_file"),
    ).toHaveLength(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("keeps a pending restore open, prevents repeat submission, and resets the workspace on success", async () => {
    const ctx = await backups();
    const epoch = ctx.session.getState().epoch;
    const pending = deferred<Snapshot>();
    ctx.bridge.hooks.set("restore_vault", () => pending.promise);
    const password = await chooseRestore(ctx);
    await ctx.user.type(password, fictionalPassword);
    await ctx.user.click(screen.getByLabelText(confirmation));
    const dialog = screen.getByRole("dialog");
    const form = dialog.querySelector("form")!;
    act(() => {
      fireEvent.submit(form);
      fireEvent.submit(form);
    });
    expect(ctx.bridge.calls.filter((c) => c === "restore_vault")).toHaveLength(
      1,
    );
    expect(
      within(dialog).getByRole("button", { name: "Restoring…" }),
    ).toBeDisabled();
    expect(password).toBeDisabled();
    expect(screen.getByLabelText(confirmation)).toBeDisabled();
    await ctx.user.click(
      within(dialog).getByRole("button", { name: "Cancel" }),
    );
    await ctx.user.click(
      within(dialog).getByRole("button", { name: "Close dialog" }),
    );
    fireEvent.keyDown(dialog, { key: "Escape" });
    fireEvent.mouseDown(dialog.parentElement!);
    expect(screen.getByRole("dialog")).toBe(dialog);
    await act(async () =>
      pending.resolve({
        ...makeSnapshot(),
        name: "Restored pending fictional copy",
      }),
    );
    expect(ctx.session.getState().epoch).toBe(epoch + 1);
    await screen.findByRole("heading", { name: /All entries/ });
    expect(
      screen.getByText("Restored pending fictional copy"),
    ).toBeInTheDocument();
    expect(
      screen.queryByLabelText("Backup master password"),
    ).not.toBeInTheDocument();
  });

  it("handles an expired selection without claiming success or locking and allows reselecting", async () => {
    const ctx = await backups();
    const password = await chooseRestore(ctx);
    ctx.bridge.hooks.set("restore_vault", async () => {
      throw {
        code: "CANCELLED",
        message: "Fictional restore selection expired.",
      };
    });
    await ctx.user.type(password, fictionalPassword);
    await ctx.user.click(screen.getByLabelText(confirmation));
    await ctx.user.click(screen.getByRole("button", { name: "Restore vault" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "selection expired",
    );
    expect(ctx.session.getState().phase).toBe("unlocked");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    ctx.bridge.hooks.delete("restore_vault");
    await ctx.user.click(
      screen.getByRole("button", { name: "Selected: fictional-backup.qkv" }),
    );
    expect(password).toHaveValue("");
    expect(screen.getByLabelText(confirmation)).not.toBeChecked();
    await ctx.user.type(password, fictionalPassword);
    await ctx.user.click(screen.getByLabelText(confirmation));
    await ctx.user.click(screen.getByRole("button", { name: "Restore vault" }));
    await screen.findByRole("heading", { name: /All entries/ });
  });

  it("discards a pending restore response after locking and drops backup credentials", async () => {
    const ctx = await backups();
    const pending = deferred<Snapshot>();
    ctx.bridge.hooks.set("restore_vault", () => pending.promise);
    const password = await chooseRestore(ctx);
    await ctx.user.type(password, fictionalPassword);
    await ctx.user.click(screen.getByLabelText(confirmation));
    await ctx.user.click(screen.getByRole("button", { name: "Restore vault" }));
    await act(async () => ctx.bridge.emit("vault-locked", { reason: "idle" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(
      screen.queryByLabelText("Backup master password"),
    ).not.toBeInTheDocument();
    await act(async () =>
      pending.resolve({
        ...makeSnapshot(),
        name: "Late fictional restore must stay hidden",
      }),
    );
    await waitFor(() =>
      expect(ctx.session.getState()).toMatchObject({
        phase: "locked",
        snapshot: null,
      }),
    );
    expect(
      screen.queryByText("Late fictional restore must stay hidden"),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Welcome back." }),
    ).toBeInTheDocument();
  });
});
