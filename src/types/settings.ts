export interface AppSettings {
  claude_cli_path: string | null;
  theme: string;
  notifications_enabled: boolean;
  /** Runs at the same time. The others wait. */
  max_runs: number;
  /** Days during which results and logs are kept. `null`: for ever. */
  keep_days: number | null;
  /** For all projects together. `null`: no limit. */
  month_budget_usd: number | null;
}

export type ExperienceMode = "simple" | "advanced";

export interface LocalSettings {
  mode: ExperienceMode;
  dismissed_hints: string[];
  successful_run_count: number;
}

export interface CliDetectResult {
  path: string | null;
  version: string | null;
  source: string | null;
}
