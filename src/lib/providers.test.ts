import { describe, expect, it } from "vitest";
import type { Provider } from "../types/provider";
import type { PipelineNode } from "../types/pipeline";
import { isShown, missingFields, nodeType } from "./nodeTypes";
import { isOfService, modelChoices } from "./providers";

const service = (over: Partial<Provider>): Provider => ({ id: "local", name: "Local", address: "http://localhost/v1", has_key: false, exposed: false, on: true, models: ["qwen3:8b"], ...over });
const claude = service({ id: "claude", name: "Claude API", address: null, models: [] });

describe("models a step can ask", () => {
  it("are those of Claude, then of each service that is on", () => {
    const choices = modelChoices([claude, service({}), service({ id: "off", on: false })], "");
    expect(choices[0].value).toBe("claude-opus-5-6");
    expect(choices.filter((c) => isOfService(c.value))).toEqual([{ value: "local/qwen3:8b", label: "qwen3:8b", hint: "Local" }]);
  });

  it("keep the chosen one, and say what prevents it", () => {
    const last = (chosen: string, ...all: Provider[]) => modelChoices([claude, ...all], chosen).slice(-1)[0];
    expect(last("local/meta/llama", service({}))).toEqual({ value: "local/meta/llama", label: "meta/llama", hint: "Local" });
    expect(last("local/qwen3:8b", service({ on: false }))?.hint).toBe("turned off");
    expect(last("local/qwen3:8b")).toEqual({ value: "local/qwen3:8b", label: "local/qwen3:8b", hint: "not on this computer" });
    expect(last("claude-opus-4-8")).toEqual({ value: "claude-opus-4-8", label: "claude-opus-4-8", hint: undefined });
  });

  it("hide what only Claude understands", () => {
    const shown = (model: string) => nodeType("llm").fields.filter((f) => isShown(f, (key) => (key === "model" ? model : undefined))).map((f) => f.key);
    expect(shown("claude-opus-5-6")).toEqual(expect.arrayContaining(["config.key", "config.effort"]));
    expect(shown("local/qwen3:8b")).not.toEqual(expect.arrayContaining(["config.key"]));
    expect(shown("local/qwen3:8b")).not.toEqual(expect.arrayContaining(["config.effort"]));
    const node: PipelineNode = { id: "a", name: "a", type: "llm", instructions: "x", model: "local/m", inputs: [], outputs: [], position: { x: 0, y: 0 } };
    expect(missingFields(node)).toEqual([]);
  });
});
