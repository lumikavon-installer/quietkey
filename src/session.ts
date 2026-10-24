import type {
  AppError,
  Bridge,
  ChangePasswordReceipt,
  CommandMap,
  Snapshot,
  Status,
} from "./types";
export interface SessionState {
  phase: "initializing" | "locked" | "welcome" | "unlocked";
  status: Status | null;
  snapshot: Snapshot | null;
  epoch: number;
  notice: string | null;
  error: string | null;
}
export const COMPLETED_NOTICE =
  "An operation completed while the session changed. Do not repeat it blindly. Unlock and check the saved vault first.";
export function errorOf(value: unknown): AppError {
  if (
    typeof value === "object" &&
    value !== null &&
    "code" in value &&
    "message" in value &&
    typeof value.code === "string" &&
    typeof value.message === "string"
  )
    return { code: value.code, message: value.message };
  return {
    code: "UNEXPECTED",
    message: "The operation could not be completed. Please try again.",
  };
}
export class VaultSession {
  private state: SessionState = {
    phase: "initializing",
    status: null,
    snapshot: null,
    epoch: 0,
    notice: null,
    error: null,
  };
  private listeners = new Set<() => void>();
  private unlisten: (() => void)[] = [];
  private initialization: Promise<void> | null = null;
  private disposed = false;
  constructor(readonly bridge: Bridge) {}
  getState = (): SessionState => this.state;
  subscribe = (fn: () => void) => {
    this.listeners.add(fn);
    return () => {
      this.listeners.delete(fn);
    };
  };
  private publish(patch: Partial<SessionState>) {
    this.state = { ...this.state, ...patch };
    this.listeners.forEach((fn) => fn());
  }
  private clear(reason?: string) {
    this.publish({
      epoch: this.state.epoch + 1,
      snapshot: null,
      phase: !this.state.status
        ? "initializing"
        : this.state.status.exists
          ? "locked"
          : "welcome",
      status: this.state.status
        ? { ...this.state.status, unlocked: false }
        : null,
      error: null,
      ...(reason ? { notice: reason } : {}),
    });
  }
  dismissNotice() {
    this.publish({ notice: null });
  }
  initialize(): Promise<void> {
    if (this.initialization) return this.initialization;
    this.initialization = (async () => {
      try {
        const registrations = await Promise.all([
          this.bridge.listen("vault-updated", () => {
            void this.syncSnapshot();
          }),
          this.bridge.listen("vault-locked", () => {
            const hadStatus = this.state.status !== null;
            this.clear();
            if (hadStatus) void this.refreshStatus();
          }),
          this.bridge.listen("vault-warning", (notice) =>
            this.publish({ notice }),
          ),
          this.bridge.listen("clipboard-warning", (notice) =>
            this.publish({ notice }),
          ),
          this.bridge.listen("master-password-changed", (receipt) =>
            this.applyPasswordReceipt(receipt),
          ),
        ]);
        if (this.disposed) {
          registrations.forEach((fn) => fn());
          return;
        }
        this.unlisten = registrations;
        // initialize_session deliberately emits a lock event. Its locked status must
        // survive that event's epoch change; no private snapshot is accepted here.
        const status = await this.bridge.invoke(
          "initialize_session",
          undefined,
        );
        if (!this.disposed)
          this.publish({
            status: { ...status, unlocked: false },
            snapshot: null,
            phase: status.exists ? "locked" : "welcome",
            error: null,
          });
      } catch (error) {
        if (!this.disposed)
          this.publish({ phase: "locked", error: errorOf(error).message });
      }
    })();
    return this.initialization;
  }
  dispose() {
    this.disposed = true;
    this.unlisten.forEach((fn) => fn());
    this.unlisten = [];
    this.clear();
    this.listeners.clear();
  }
  async refreshStatus() {
    const epoch = this.state.epoch;
    try {
      const status = await this.bridge.invoke("get_status", undefined);
      if (epoch === this.state.epoch && !this.disposed)
        this.publish({
          status,
          ...(!this.state.snapshot
            ? {
                phase: status.exists
                  ? ("locked" as const)
                  : ("welcome" as const),
              }
            : {}),
        });
    } catch {
      /* A status read never restores a session or hides its original warning. */
    }
  }
  async syncSnapshot() {
    const epoch = this.state.epoch;
    try {
      const snapshot = await this.bridge.invoke("get_snapshot", undefined);
      if (epoch === this.state.epoch && !this.disposed)
        this.publish({
          snapshot,
          phase: "unlocked",
          status: {
            exists: true,
            unlocked: true,
            vaultPath: this.state.status?.vaultPath ?? "",
          },
        });
    } catch {
      /* A locked service never restores a snapshot. */
    }
  }
  async unlockGesture(pattern: string) {
    const snapshot = await this.read("unlock_gesture", { pattern });
    if (snapshot)
      this.publish({
        snapshot,
        phase: "unlocked",
        epoch: this.state.epoch + 1,
        status: {
          exists: true,
          unlocked: true,
          vaultPath: this.state.status?.vaultPath ?? "",
        },
        error: null,
      });
    return snapshot;
  }
  async unlockPin(pin: string) {
    const snapshot = await this.read("unlock_pin", { pin });
    if (snapshot)
      this.publish({
        snapshot,
        phase: "unlocked",
        epoch: this.state.epoch + 1,
        status: {
          exists: true,
          unlocked: true,
          vaultPath: this.state.status?.vaultPath ?? "",
        },
        error: null,
      });
    return snapshot;
  }
  private handleFailure(error: AppError, epoch: number) {
    if (epoch !== this.state.epoch || this.disposed) return;
    if (
      ["LOCKED", "PERSISTENCE_UNCERTAIN", "PERSISTENCE_UNKNOWN"].includes(
        error.code,
      )
    ) {
      this.clear(error.code === "LOCKED" ? undefined : error.message);
      void this.refreshStatus();
    }
    if (error.code === "COMPLETED_SESSION_CHANGED") {
      this.clear(COMPLETED_NOTICE);
      void this.refreshStatus();
    }
  }
  async read<K extends keyof CommandMap>(
    command: K,
    request: CommandMap[K]["request"],
  ): Promise<CommandMap[K]["response"] | undefined> {
    const epoch = this.state.epoch;
    try {
      const value = await this.bridge.invoke(command, request);
      return epoch === this.state.epoch && !this.disposed ? value : undefined;
    } catch (value) {
      if (epoch !== this.state.epoch || this.disposed) return undefined;
      const error = errorOf(value);
      this.handleFailure(error, epoch);
      if (error.code === "CANCELLED") {
        this.publish({
          notice:
            "The operation was interrupted or its selection expired. Reopen the view and try again.",
        });
        return undefined;
      }
      throw error;
    }
  }
  async authenticate(
    command: "create_vault" | "unlock_vault",
    masterPassword: string,
    name = "My quiet space",
  ) {
    const epoch = this.state.epoch;
    let snapshot: Snapshot | undefined;
    try {
      snapshot =
        command === "create_vault"
          ? await this.read(command, { masterPassword, name })
          : await this.read(command, { masterPassword });
    } catch (error) {
      if (
        command === "unlock_vault" &&
        errorOf(error).code === "NOT_FOUND" &&
        epoch === this.state.epoch
      ) {
        await this.refreshStatus();
      }
      throw error;
    }
    if (snapshot)
      this.publish({
        snapshot,
        epoch: this.state.epoch + 1,
        phase: "unlocked",
        status: {
          exists: true,
          unlocked: true,
          vaultPath: this.state.status?.vaultPath ?? "",
        },
        error: null,
      });
    return snapshot;
  }
  async mutate<
    K extends
      | "save_entry"
      | "delete_entry"
      | "delete_entries"
      | "save_group"
      | "delete_group"
      | "update_settings",
  >(command: K, request: CommandMap[K]["request"]) {
    const snapshot = await this.read(command, request);
    if (snapshot) this.publish({ snapshot });
    return snapshot;
  }
  async importCommit(request: CommandMap["commit_import"]["request"]) {
    const result = await this.read("commit_import", request);
    if (result) this.publish({ snapshot: result.snapshot });
    return result;
  }
  async restore(request: CommandMap["restore_vault"]["request"]) {
    const snapshot = await this.read("restore_vault", request);
    if (snapshot)
      this.publish({
        epoch: this.state.epoch + 1,
        snapshot,
        phase: "unlocked",
        status: {
          exists: true,
          unlocked: true,
          vaultPath: this.state.status?.vaultPath ?? "",
        },
      });
    return snapshot;
  }
  private applyPasswordReceipt(receipt: ChangePasswordReceipt) {
    const notice =
      receipt.warning ??
      (receipt.recoveryRekeyed
        ? "Master password changed. Use your new password. Existing external backups still need their original password."
        : "Master password changed. Use your new password for this vault. An older recovery copy may still need the old password.");
    if (receipt.sessionLocked) this.clear(notice);
    else this.publish({ epoch: this.state.epoch + 1, notice });
  }
  async changePassword(
    request: CommandMap["change_master_password"]["request"],
  ) {
    const epoch = this.state.epoch;
    const receipt = await this.read("change_master_password", request);
    if (receipt && epoch === this.state.epoch)
      this.applyPasswordReceipt(receipt);
    return receipt;
  }
  async lock() {
    this.clear();
    try {
      await this.bridge.invoke("lock_vault", undefined);
    } catch {
      this.publish({
        notice:
          "The lock command could not be confirmed. Close the application to protect your vault.",
      });
    }
    void this.refreshStatus();
  }
  activity() {
    if (this.state.phase === "unlocked")
      void this.read("record_activity", undefined).catch(() => {});
  }
}
