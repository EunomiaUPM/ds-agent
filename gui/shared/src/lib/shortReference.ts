const localPart = (id: string) => id.slice(id.lastIndexOf(":") + 1) || id;

/** Disambiguate references on this page without changing the value copied. */
export function shortReference(id: string, items: { id: string }[] = []): string {
  const key = localPart(id);
  const others = items.filter((item) => item.id !== id).map((item) => localPart(item.id));
  for (let length = 8; length < key.length; length += 4) {
    const prefix = key.slice(0, length);
    if (!others.some((other) => other.startsWith(prefix))) return prefix;
  }
  return others.includes(key) ? id : key;
}
