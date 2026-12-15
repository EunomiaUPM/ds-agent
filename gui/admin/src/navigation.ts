import type { QueryClient } from "@tanstack/react-query";

// Give a cold list time to arrive while the current screen is still mounted.
// After the budget, the destination takes over with its own loading/error state.
export async function preparePage(load: Promise<unknown>) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      load,
      new Promise<void>((resolve) => {
        timer = setTimeout(resolve, 450);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

export const firstPage = { limit: 10, sort: "created_at_desc" } as const;
export const pageCache = { staleTime: 1500, retry: false };
export function prepareList(
  client: QueryClient,
  queryKey: string[],
  queryFn: () => Promise<unknown>,
) {
  return preparePage(
    client.prefetchQuery({ queryKey: [...queryKey, firstPage], queryFn, ...pageCache }),
  );
}
