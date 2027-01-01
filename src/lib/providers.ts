import { MODEL_OPTIONS } from "../data/models";
import type { Provider } from "../types/provider";

/** `service/model` names a model of another service. Mirrors `split` in `core/src/providers/mod.rs`. */
export const isOfService = (model: unknown) => typeof model === "string" && model.includes("/");

/** More would make the list hard to use: the others can be typed. */
const SHOWN = 40;

interface Choice { value: string; label: string; hint?: string }

/** Models a step can ask, those of Claude first. The chosen one is always there, with what prevents it. */
export function modelChoices(providers: Provider[], chosen: string): Choice[] {
  const choices: Choice[] = MODEL_OPTIONS.map((m) => ({ ...m }));
  for (const { id, name, address, on, models } of providers) {
    if (address === null || !on) continue;
    choices.push(...models.slice(0, SHOWN).map((model) => ({ value: `${id}/${model}`, label: model, hint: name })));
  }
  if (chosen && !choices.some((c) => c.value === chosen)) {
    const service = isOfService(chosen) ? chosen.slice(0, chosen.indexOf("/")) : null;
    const found = providers.find((p) => p.id === service);
    const problem = service === null || found?.on ? undefined : found ? "turned off" : "not on this computer";
    choices.push({ value: chosen, label: found ? chosen.slice(found.id.length + 1) : chosen, hint: problem ?? found?.name });
  }
  return choices;
}
