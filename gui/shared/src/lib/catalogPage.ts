/** Controlled DataTable uses the supplied page verbatim. Bound restored URLs to the current result set. */
export function catalogPage<T>(items: T[], requested = 1, limit = 10) {
  const page = Math.min(Math.max(1, requested), Math.max(1, Math.ceil(items.length / limit)));
  return { page, limit, rows: items.slice((page - 1) * limit, page * limit) };
}
