export type RuleAction = "allow" | "ask" | "block";

export interface Rule {
  /** Words of a command, `*` standing for anything. */
  pattern: string;
  action: RuleAction;
}

/** What a project may do by itself. */
export interface Policy {
  rules: Rule[];
  /** Commands that no rule mentions. */
  otherwise: RuleAction;
  /** null: the user's own Claude settings. */
  claude_mode: "plan" | "acceptEdits" | null;
}
