/** Opt-in test-only JSON stdio AppService adapter. No production IPC substitution. */
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import type { Bridge, CommandMap, EventMap, Snapshot } from "../types";
interface Wire {
  ready?: boolean;
  protocol?: number;
  id?: number;
  ok?: boolean;
  value?: unknown;
  error?: { code: string; message: string };
  events?: { name: keyof EventMap; payload: unknown }[];
}
export interface PersistedReport {
  snapshot: Snapshot;
  entryCount: number;
  groupCount: number;
  byteLength: number;
  validEncryptedEnvelope: boolean;
  containsMasterPassword: boolean;
  backup: Omit<PersistedReport, "backup"> | null;
}
export interface NativeAdapter extends Bridge {
  commands: string[];
  testCommand<T>(command: string, request?: unknown): Promise<T>;
  close(): Promise<void>;
}
export async function createNativeAdapter(): Promise<NativeAdapter> {
  const binary = process.env.QUIETKEY_NATIVE_TEST_BINARY;
  if (!binary)
    throw new Error(
      "Set QUIETKEY_NATIVE_TEST_BINARY to the newly compiled recovered native test binary.",
    );
  const child = spawn(
    binary,
    [
      "--ignored",
      "--exact",
      "stdio_tests::real_rust_stdio_driver",
      "--nocapture",
    ],
    {
      stdio: ["pipe", "pipe", "pipe"],
      env: { ...process.env, RUST_TEST_THREADS: "1" },
    },
  );
  const pending = new Map<
    number,
    {
      resolve: (value: unknown) => void;
      reject: (error: unknown) => void;
      timer: ReturnType<typeof setTimeout>;
    }
  >();
  const handlers = new Map<string, Set<(payload: unknown) => void>>();
  const commands: string[] = [];
  let next = 1,
    closed = false,
    ready = false;
  let readyResolve!: () => void, readyReject!: (error: Error) => void;
  const waiting = new Promise<void>((resolve, reject) => {
    readyResolve = resolve;
    readyReject = reject;
  });
  const readyTimer = setTimeout(
    () =>
      readyReject(
        new Error(
          "Native test service did not become ready within 20 seconds.",
        ),
      ),
    20000,
  );
  let exitResolve!: (code: number | null) => void;
  const exited = new Promise<number | null>((resolve) => {
    exitResolve = resolve;
  });
  function fail(message: string) {
    const error = new Error(message);
    if (!ready) readyReject(error);
    for (const item of pending.values()) {
      clearTimeout(item.timer);
      item.reject(error);
    }
    pending.clear();
  }
  const lines = createInterface({ input: child.stdout });
  lines.on("line", (line: string) => {
    const index = line.indexOf("QUIETKEY_JSON:");
    if (index < 0) return;
    if (line.length > 4 * 1024 * 1024) {
      fail("Native test response exceeded its bounded size.");
      return;
    }
    let wire: Wire;
    try {
      wire = JSON.parse(line.slice(index + "QUIETKEY_JSON:".length)) as Wire;
    } catch {
      fail("Native test service returned invalid JSON.");
      return;
    }
    if (wire.ready && wire.protocol === 1) {
      ready = true;
      clearTimeout(readyTimer);
      readyResolve();
      return;
    }
    for (const event of wire.events ?? []) {
      for (const handler of handlers.get(event.name) ?? [])
        handler(event.payload);
    }
    if (typeof wire.id !== "number") return;
    const item = pending.get(wire.id);
    if (!item) return;
    pending.delete(wire.id);
    clearTimeout(item.timer);
    if (wire.ok) item.resolve(wire.value);
    else
      item.reject(
        wire.error ?? {
          code: "TEST_PROTOCOL",
          message: "Native test command failed.",
        },
      );
  });
  // Never persist raw stdout/stderr or request/response payloads: they can contain fictional secrets.
  child.stderr.on("data", () => {});
  child.on("error", () => fail("Native test service could not start."));
  child.on("exit", (code) => {
    clearTimeout(readyTimer);
    exitResolve(code);
    if (!closed) fail("Native test service exited unexpectedly.");
  });
  function request<T>(command: string, value?: unknown): Promise<T> {
    if (closed)
      return Promise.reject(new Error("Native test adapter is closed."));
    const id = next++;
    commands.push(command);
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`Native command ${command} exceeded 60 seconds.`));
      }, 60000);
      pending.set(id, {
        resolve: (result) => resolve(result as T),
        reject,
        timer,
      });
      child.stdin.write(
        JSON.stringify({
          id,
          command,
          ...(value === undefined ? {} : { request: value }),
        }) + "\n",
        (error) => {
          if (error) {
            const item = pending.get(id);
            if (item) {
              clearTimeout(item.timer);
              pending.delete(id);
              reject(new Error("Native test request could not be written."));
            }
          }
        },
      );
    });
  }
  try {
    await waiting;
  } catch (error) {
    closed = true;
    child.stdin.end();
    child.kill("SIGTERM");
    lines.close();
    throw error;
  }
  return {
    commands,
    invoke<K extends keyof CommandMap>(
      command: K,
      value: CommandMap[K]["request"],
    ) {
      return request<CommandMap[K]["response"]>(command, value);
    },
    async listen<K extends keyof EventMap>(
      event: K,
      handler: (payload: EventMap[K]) => void,
    ) {
      const set = handlers.get(event) ?? new Set();
      handlers.set(event, set);
      set.add(handler as (payload: unknown) => void);
      return () => {
        set.delete(handler as (payload: unknown) => void);
      };
    },
    testCommand: request,
    async close() {
      if (closed) return;
      closed = true;
      fail("Native test adapter closed.");
      child.stdin.end();
      let timer: ReturnType<typeof setTimeout> | undefined;
      try {
        const code = await Promise.race([
          exited,
          new Promise<never>((_, reject) => {
            timer = setTimeout(() => {
              child.kill("SIGTERM");
              reject(
                new Error(
                  "Native EOF cleanup could not be confirmed within 15 seconds.",
                ),
              );
            }, 15000);
          }),
        ]);
        if (code !== 0)
          throw new Error("Native test service exited unsuccessfully.");
      } finally {
        if (timer) clearTimeout(timer);
        lines.close();
        handlers.clear();
      }
    },
  };
}
