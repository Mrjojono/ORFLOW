import type { Budget } from "../types/run";
import { formatCost } from "./format";
import { folderName } from "./runs";

/** Share of a budget from which the user is told. */
const NEAR = 0.8;

export type Level = "fine" | "near" | "over";

export const levelOf = ({ spent_usd, limit_usd }: Budget): Level =>
  spent_usd >= limit_usd ? "over" : spent_usd >= limit_usd * NEAR ? "near" : "fine";

export const budgetName = (budget: Budget) => (budget.project_path ? folderName(budget.project_path) : "all projects");

export function describeBudget(budget: Budget): string {
  const amounts = `${formatCost(budget.spent_usd)} of ${formatCost(budget.limit_usd)} spent this month in ${budgetName(budget)}`;
  return levelOf(budget) === "over" ? `Budget used up: ${amounts}` : `Budget nearly used up: ${amounts}`;
}

/** What the user was already told, for one month. */
export interface Told {
  month: string;
  levels: Record<string, string>;
}

const monthOf = (now: Date) => `${now.getFullYear()}-${now.getMonth() + 1}`;

/** Budgets to speak of now: each level once a month, and again if the limit changes. */
export function newAlerts(budgets: Budget[], told: Told | null, now = new Date()): { alerts: Budget[]; told: Told } {
  const month = monthOf(now);
  const levels = told?.month === month ? { ...told.levels } : {};
  const alerts = budgets.filter((budget) => {
    const key = budget.project_path ?? "";
    const level = levelOf(budget);
    const state = `${level} ${budget.limit_usd}`;
    const isNew = level !== "fine" && levels[key] !== state;
    if (level === "fine") delete levels[key];
    else levels[key] = state;
    return isNew;
  });
  return { alerts, told: { month, levels } };
}
