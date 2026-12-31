export interface ProjectInfo {
  path: string;
  name: string;
  has_claude_dir: boolean;
  agent_count: number;
  /** null: the user has never been asked. Without trust, nothing runs. */
  trusted: boolean | null;
}

export interface RecentProject {
  path: string;
  name: string;
  last_opened: number;
}

export interface RecentProjects {
  projects: RecentProject[];
}
