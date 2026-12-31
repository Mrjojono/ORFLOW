import type { PipelineInfo } from "../types/pipeline";

export const MISSING_PIPELINE = "Pipeline not found";

/** The pipeline a step calls: by identity, or by name in older files. */
export const calledPipeline = (pipelines: PipelineInfo[], ref: string | undefined) =>
  ref ? pipelines.find((p) => p.id === ref) ?? pipelines.find((p) => p.name === ref) : undefined;
