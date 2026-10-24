import { describe, expect, it } from "vitest";
import { COMPLETED_NOTICE, VaultSession } from "../session";
import {
  deferred,
  fictionalPassword,
  FixtureBridge,
  makeSnapshot,
} from "./fixture";
import type { ChangePasswordReceipt, Entry, Snapshot } from "../types";
async function opened() {
  const bridge = new FixtureBridge(),
    session = new VaultSession(bridge);
  await session.initialize();
  await session.authenticate("unlock_vault", fictionalPassword);
  return { bridge, session };
}
describe("native session boundaries, recovered version", () => {
  it("accepts locked initialization status despite its own lock event", async () => {
    const bridge = new FixtureBridge(),
      session = new VaultSession(bridge);
    bridge.unlocked = true;
    await session.initialize();
    expect(session.getState()).toMatchObject({
      phase: "locked",
      snapshot: null,
      status: { exists: true, unlocked: false },
    });
    expect(bridge.unlocked).toBe(false);
    expect(bridge.calls).toEqual(["initialize_session"]);
  });
  it("initializes once across repeated StrictMode effects", async () => {
    const bridge = new FixtureBridge(),
      session = new VaultSession(bridge);
    await Promise.all([session.initialize(), session.initialize()]);
    expect(bridge.calls).toEqual(["initialize_session"]);
  });
  it("shows welcome only from native exists false", async () => {
    const bridge = new FixtureBridge();
    bridge.exists = false;
    const session = new VaultSession(bridge);
    await session.initialize();
    expect(session.getState().phase).toBe("welcome");
  });
  it("clears snapshot synchronously on a lock event", async () => {
    const { bridge, session } = await opened();
    const old = session.getState().epoch;
    bridge.emit("vault-locked", { reason: "idle" });
    expect(session.getState().snapshot).toBeNull();
    expect(session.getState().epoch).toBe(old + 1);
  });
  it("drops a late secret success after lock and a newer unlock", async () => {
    const { bridge, session } = await opened();
    const pending = deferred<Entry>();
    bridge.hooks.set("get_entry", () => pending.promise);
    const read = session.read("get_entry", { id: "e1" });
    await session.lock();
    await session.authenticate("unlock_vault", fictionalPassword);
    pending.resolve(bridge.fullEntry());
    expect(await read).toBeUndefined();
    expect(session.getState().phase).toBe("unlocked");
  });
  it("ignores a stale LOCKED rejection instead of locking a new session", async () => {
    const { bridge, session } = await opened();
    const pending = deferred<Entry>();
    bridge.hooks.set("get_entry", () => pending.promise);
    const read = session.read("get_entry", { id: "e1" });
    await session.lock();
    await session.authenticate("unlock_vault", fictionalPassword);
    pending.reject({ code: "LOCKED", message: "old" });
    expect(await read).toBeUndefined();
    expect(session.getState().phase).toBe("unlocked");
  });
  it.each(["LOCKED", "PERSISTENCE_UNCERTAIN", "PERSISTENCE_UNKNOWN"])(
    "fails closed for current %s error",
    async (code) => {
      const { bridge, session } = await opened();
      bridge.hooks.set("get_entry", async () => {
        throw { code, message: "safe failure" };
      });
      await expect(
        session.read("get_entry", { id: "e1" }),
      ).rejects.toMatchObject({ code });
      expect(session.getState().snapshot).toBeNull();
    },
  );
  it("does not confuse generation cancellation with a native lock", async () => {
    const { bridge, session } = await opened();
    bridge.hooks.set("get_entry", async () => {
      throw { code: "CANCELLED", message: "old generation" };
    });
    expect(await session.read("get_entry", { id: "e1" })).toBeUndefined();
    expect(session.getState().phase).toBe("unlocked");
    expect(session.getState().notice).toMatch(
      /interrupted or its selection expired/,
    );
  });
  it("backup destination uncertainty retains live session", async () => {
    const { bridge, session } = await opened();
    bridge.hooks.set("backup_vault", async () => {
      throw {
        code: "BACKUP_UNCERTAIN",
        message: "Backup may already exist; live vault unchanged.",
      };
    });
    await expect(session.read("backup_vault", undefined)).rejects.toMatchObject(
      { code: "BACKUP_UNCERTAIN" },
    );
    expect(session.getState().snapshot).not.toBeNull();
    expect(bridge.unlocked).toBe(true);
  });
  it("restore advances epoch even when revision is unchanged", async () => {
    const { session } = await opened();
    const old = session.getState().epoch;
    const revision = session.getState().snapshot!.revision;
    await session.restore({
      selectionId: "fictional-backup",
      masterPassword: fictionalPassword,
    });
    expect(session.getState().epoch).toBe(old + 1);
    expect(session.getState().snapshot!.revision).toBe(revision);
  });
  it("late restore cannot unlock after a lock", async () => {
    const { bridge, session } = await opened();
    const pending = deferred<Snapshot>();
    bridge.hooks.set("restore_vault", () => pending.promise);
    const restoring = session.restore({
      selectionId: "fictional-backup",
      masterPassword: fictionalPassword,
    });
    await session.lock();
    pending.resolve(makeSnapshot());
    expect(await restoring).toBeUndefined();
    expect(session.getState().snapshot).toBeNull();
  });
  it("rekey receipt advances epoch once and keeps a committed notice", async () => {
    const { session } = await opened();
    const epoch = session.getState().epoch;
    await session.changePassword({
      currentPassword: fictionalPassword,
      newPassword: "FictionalNewOnly!2026",
    });
    expect(session.getState().epoch).toBe(epoch + 1);
    expect(session.getState().notice).toMatch(/Master password changed/);
    expect(session.getState().snapshot).not.toBeNull();
  });
  it("global partial rekey receipt survives locked request cancellation", async () => {
    const { bridge, session } = await opened();
    const pending = deferred<ChangePasswordReceipt>();
    bridge.hooks.set("change_master_password", () => pending.promise);
    const changing = session.changePassword({
      currentPassword: fictionalPassword,
      newPassword: "FictionalNewOnly!2026",
    });
    bridge.emit("vault-locked", { reason: "idle" });
    bridge.emit("master-password-changed", {
      changed: true,
      durabilityConfirmed: false,
      recoveryRekeyed: false,
      sessionLocked: true,
      warning: "Changed; older recovery needs its original password.",
    });
    pending.reject({ code: "CANCELLED", message: "stale" });
    expect(await changing).toBeUndefined();
    expect(session.getState().notice).toBe(
      "Changed; older recovery needs its original password.",
    );
  });
  it("clipboard and vault warnings survive lock without private state", async () => {
    const { bridge, session } = await opened();
    bridge.emit("vault-locked", { reason: "idle" });
    bridge.emit("clipboard-warning", "Clipboard could not be cleared.");
    expect(session.getState().notice).toMatch(/Clipboard/);
    bridge.emit("vault-warning", "Durability could not be confirmed.");
    expect(session.getState().notice).toMatch(/Durability/);
    expect(session.getState().snapshot).toBeNull();
  });
  it("completed-session-changed refreshes only safe status and never encourages blind retry", async () => {
    const bridge = new FixtureBridge();
    bridge.exists = false;
    const session = new VaultSession(bridge);
    await session.initialize();
    bridge.hooks.set("create_vault", async () => {
      bridge.exists = true;
      throw {
        code: "COMPLETED_SESSION_CHANGED",
        message: "untrusted request message",
      };
    });
    await expect(
      session.authenticate("create_vault", fictionalPassword),
    ).rejects.toMatchObject({ code: "COMPLETED_SESSION_CHANGED" });
    await Promise.resolve();
    expect(session.getState().notice).toBe(COMPLETED_NOTICE);
    expect(bridge.calls).toContain("get_status");
    expect(bridge.calls).not.toContain("get_snapshot");
    expect(session.getState().status?.exists).toBe(true);
  });
  it("ordinary get_status never restores snapshot or resets activity", async () => {
    const { bridge, session } = await opened();
    await session.lock();
    bridge.unlocked = true;
    await session.refreshStatus();
    expect(session.getState().snapshot).toBeNull();
    expect(session.getState().phase).toBe("locked");
    expect(bridge.calls).not.toContain("record_activity");
  });
  it("mutation revision conflict does not change displayed snapshot", async () => {
    const { session } = await opened();
    await expect(
      session.mutate("delete_entry", { id: "e1", revision: 0 }),
    ).rejects.toMatchObject({ code: "CONFLICT" });
    expect(session.getState().snapshot!.entries).toHaveLength(1);
  });
  it("refreshes safe existence after a create commit is followed by a lock event before its response", async () => {
    const bridge = new FixtureBridge();
    bridge.exists = false;
    const session = new VaultSession(bridge);
    await session.initialize();
    const pending = deferred<Snapshot>();
    bridge.hooks.set("create_vault", () => pending.promise);
    const creating = session.authenticate("create_vault", fictionalPassword);
    bridge.exists = true;
    bridge.emit("vault-locked", { reason: "idle" });
    await Promise.resolve();
    pending.resolve(makeSnapshot());
    expect(await creating).toBeUndefined();
    await Promise.resolve();
    expect(session.getState().status?.exists).toBe(true);
    expect(session.getState().phase).toBe("locked");
    expect(bridge.calls).not.toContain("get_snapshot");
  });
  it("keeps the initializing view until its locked handshake returns", async () => {
    const bridge = new FixtureBridge(),
      pending = deferred<{
        exists: boolean;
        unlocked: boolean;
        vaultPath: string;
      }>();
    bridge.hooks.set("initialize_session", () => {
      bridge.emit("vault-locked", { reason: "window" });
      return pending.promise;
    });
    const session = new VaultSession(bridge);
    const initializing = session.initialize();
    await Promise.resolve();
    await Promise.resolve();
    expect(session.getState().phase).toBe("initializing");
    pending.resolve({
      exists: true,
      unlocked: false,
      vaultPath: "/fictional/vault.qkv",
    });
    await initializing;
    expect(session.getState().phase).toBe("locked");
  });
});
