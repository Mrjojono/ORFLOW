import { expect, it } from "vitest";
import { calledPipeline } from "./calledPipeline";

const info = (id: string | null, name: string) => ({ id, name, path: `/${name}`, description: "", node_count: 1, variables: {}, returns: [] });

it("finds the pipeline a step calls, whatever its name has become", () => {
  const pipelines = [info(null, "old"), info("a", "b"), info("b", "renamed")];
  expect(calledPipeline(pipelines, "b")?.name).toBe("renamed");
  expect(calledPipeline(pipelines, "old")?.name).toBe("old");
  expect(calledPipeline(pipelines, "gone")).toBeUndefined();
  expect(calledPipeline(pipelines, "")).toBeUndefined();
});
