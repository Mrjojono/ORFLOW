const simplify = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Items whose text holds every word typed, whatever the accents and capitals. */
export function search<T>(items: T[], typed: string, text: (item: T) => string): T[] {
  const words = simplify(typed).split(/\s+/).filter(Boolean);
  return items.filter((item) => {
    const content = simplify(text(item));
    return words.every((word) => content.includes(word));
  });
}
