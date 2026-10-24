import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Bridge, CommandMap, EventMap } from "./types";
export function isDesktop(): boolean {
  return isTauri();
}
export const nativeBridge: Bridge = {
  invoke<K extends keyof CommandMap>(
    command: K,
    request: CommandMap[K]["request"],
  ) {
    return invoke<CommandMap[K]["response"]>("invoke_backend", {
      command,
      request: request ?? null,
    });
  },
  async listen<K extends keyof EventMap>(
    event: K,
    handler: (payload: EventMap[K]) => void,
  ) {
    return listen<EventMap[K]>(event, ({ payload }) => handler(payload));
  },
};
