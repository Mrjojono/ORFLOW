export interface ProjectInfo {
  path: string;
  name: string;
  has_claude_dir: boolean;
  agent_count: number;
  /** null: the user has never been asked. Without trust, nothing runs. */
  trusted: boolean | null;
}

export interface Document {
  /** From the folder of the project. */
  path: string;
  /** When it is useful. */
  about: string;
}

/** What AI steps are told about the project. Mirrors `core/src/brief.rs`; what this version does not know is kept. */
export interface Brief {
  instructions: string;
  documents: Document[];
  /** For AI steps, when neither they nor their pipeline choose one. */
  model: string | null;
}

export interface BriefView {
  brief: Brief;
  /** Documents that are no longer there. */
  missing: string[];
  /** Claude Code reads CLAUDE.md by itself. */
  has_claude_md: boolean;
}

export interface RecentProject {
  path: string;
  name: string;
  last_opened: number;
}

export interface RecentProjects {
  projects: RecentProject[];
}
