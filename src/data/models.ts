/** Models offered in every list. Empty means "whatever is set above". Prices: `core/src/models.rs`. */
export const MODEL_OPTIONS = [
  { value: "claude-opus-5-6", label: "Opus 5.6" },
  { value: "claude-sonnet-5-6", label: "Sonnet 5.6" },
  { value: "claude-haiku-5-5", label: "Haiku 5.5" },
  { value: "claude-fable-5-2", label: "Fable 5.2" },
];

/** As in the lists, or its full name when it is not in them. */
export const modelName = (id: string) => MODEL_OPTIONS.find((m) => m.value === id)?.label ?? id;
