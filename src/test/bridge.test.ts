import { describe, expect, it, vi } from "vitest";
const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  listen: vi.fn(),
  isTauri: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: mocks.invoke,
  isTauri: mocks.isTauri,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));
import { isDesktop, nativeBridge } from "../bridge";
describe("real Tauri bridge envelope", () => {
  it("wraps logical request inside the single production native dispatcher", async () => {
    mocks.invoke.mockResolvedValue({ id: "fictional" });
    await nativeBridge.invoke("get_entry", { id: "fictional" });
    expect(mocks.invoke).toHaveBeenLastCalledWith("invoke_backend", {
      command: "get_entry",
      request: { id: "fictional" },
    });
  });
  it("sends null for zero-argument logical commands", async () => {
    mocks.invoke.mockResolvedValue(null);
    await nativeBridge.invoke("initialize_session", undefined);
    expect(mocks.invoke).toHaveBeenLastCalledWith("invoke_backend", {
      command: "initialize_session",
      request: null,
    });
  });
  it("unwraps native warning event payload and returns unlisten", async () => {
    const handler = vi.fn(),
      unlisten = vi.fn();
    mocks.listen.mockImplementation(
      async (
        _event: string,
        callback: (event: { payload: string }) => void,
      ) => {
        callback({ payload: "A safe native warning." });
        return unlisten;
      },
    );
    const stop = await nativeBridge.listen("vault-warning", handler);
    expect(handler).toHaveBeenCalledWith("A safe native warning.");
    stop();
    expect(unlisten).toHaveBeenCalledOnce();
  });
  it("uses the official Tauri presence check rather than storage or URL flags", () => {
    mocks.isTauri.mockReturnValue(false);
    expect(isDesktop()).toBe(false);
  });
});
