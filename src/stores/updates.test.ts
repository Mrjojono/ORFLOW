import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LiveRun } from "./runStore";
import type { UpdateCheck } from "../types/settings";

let answer: UpdateCheck | Error;
const calls: string[] = [];
/** What happens during the download. */
let meanwhile = () => {};
let installs: () => boolean = () => true;
let progress: (e: { payload: number }) => void = () => {};

vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, then: typeof progress) => { progress = then; return () => { progress = () => {}; }; },
}));
vi.mock("../lib/tauri", async (original) => ({
  ...(await original<object>()),
  checkUpdate: async () => { if (answer instanceof Error) throw answer.message; return answer; },
  downloadUpdate: async () => { calls.push("download"); progress({ payload: 40 }); meanwhile(); },
  installUpdate: async (stopRuns: boolean) => { calls.push(`install ${stopRuns}`); return installs(); },
}));
const { useUpdateStore } = await import("./updateStore");
const { useRunStore } = await import("./runStore");
const { useUIStore } = await import("./uiStore");
const { usePipelineStore } = await import("./pipelineStore");
const store = () => useUpdateStore.getState();
const running = { r1: { state: { run_id: "r1", status: "running" }, questions: [] } } as unknown as Record<string, LiveRun>;
/** Answer the question that is asked, once it is. */
const choose = async (value: string) => {
  await vi.waitFor(() => expect(useUIStore.getState().dialog).not.toBeNull());
  const { title, message } = useUIStore.getState().dialog!;
  useUIStore.getState().answer(value);
  return `${title}. ${message}`;
};

beforeEach(async () => {
  calls.length = 0;
  meanwhile = () => {};
  installs = () => true;
  answer = { state: "found", version: "0.3.0", notes: "New" };
  useRunStore.setState({ runs: {} });
  usePipelineStore.setState({ leavePipeline: async () => true });
  useUpdateStore.setState(useUpdateStore.getInitialState());
  await store().check();
});

describe("new versions", () => {
  it("only announces what it finds", () => {
    expect(store().found?.version).toBe("0.3.0");
    expect([store().open, calls]).toEqual([false, []]);
  });

  it("says nothing of a failure the user did not ask for, and keeps what was known", async () => {
    answer = new Error("offline");
    await store().check(true);
    expect([store().error, store().found?.version, store().step]).toEqual([null, "0.3.0", "idle"]);
    await store().check();
    expect(store().error).toBe("offline");
  });

  it("installs at once when nothing runs", async () => {
    await store().install();
    expect(calls).toEqual(["download", "install false"]);
    expect(store().percent).toBe(40);
  });

  it("asks before it stops a run that started during the download", async () => {
    meanwhile = () => useRunStore.setState({ runs: running });
    const installing = store().install();
    expect(await choose("stay")).toContain("stops it");
    await installing;
    expect([calls, store().step]).toEqual([["download"], "idle"]);

    const again = store().install();
    await choose("leave");
    await again;
    expect(calls[calls.length - 1]).toBe("install true");
  });

  it("waits for a restart when a run started during the installation", async () => {
    installs = () => false;
    await store().install();
    expect(store().step).toBe("installed");
    useRunStore.setState({ runs: running });
    const restarting = store().install();
    await choose("leave");
    await restarting;
    // Not downloaded twice
    expect(calls).toEqual(["download", "install false", "install true"]);
  });

  it("does not install over changes that could not be saved", async () => {
    usePipelineStore.setState({ leavePipeline: async () => { throw "disk full"; } });
    await store().install();
    expect([calls, store().step, store().error]).toEqual([["download"], "idle", "disk full"]);
  });

  it("tells why an update was refused, and can try again", async () => {
    installs = () => { throw "The signature of the update is not right: nothing was installed"; };
    await store().install();
    expect(store().error).toContain("signature");
    expect(store().step).toBe("idle");
  });
});
