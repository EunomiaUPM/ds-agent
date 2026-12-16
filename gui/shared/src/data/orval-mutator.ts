import { customInstance as answering, type CustomInstanceOptions } from "@eunomia/ui";

export {
  setApiGatewayBase,
  getApiGatewayBase,
  UNAUTHORIZED_EVENT,
  type RequestConfig,
  type CustomInstanceOptions,
  type ErrorType,
  type BodyType,
} from "@eunomia/ui";

/** An action the agent refused or failed, with the reason in its body. */
export class HttpError extends Error {
  constructor(
    readonly status: number,
    readonly data: unknown,
  ) {
    super(reasonOf(data) ?? `The request failed (HTTP ${status})`);
  }
}

/** The first of `details`, `message` or `error`; a peer's body passed on in `details` is read in
 *  turn. */
function reasonOf(data: unknown): string | undefined {
  const body = (data ?? {}) as { details?: unknown; message?: unknown; error?: unknown };
  const reason = [body.details, body.message, body.error].find(
    (r): r is string => typeof r === "string" && r !== "",
  );
  if (reason?.startsWith("{")) {
    try {
      return reasonOf(JSON.parse(reason)) ?? reason;
    } catch {
      return reason;
    }
  }
  return reason;
}

/** Every reason of a refused action, once each; its message when it lists none. */
export function reasonsOf(error: unknown): string[] {
  const body = (error instanceof HttpError ? error.data : {}) as {
    reasons?: { message?: string }[];
  };
  const messages = (body?.reasons ?? []).flatMap((r) => (r.message ? [r.message] : []));
  if (messages.length > 0) return [...new Set(messages)];
  return [error instanceof Error ? error.message : String(error)];
}

/** The client that answers errors too, for callers that read the failure themselves. */
export const customInstanceRaw = answering;

/** `@eunomia/ui`'s client, but an action (not a GET) that fails throws an {@link HttpError}, so
 *  a dialog that only awaits it does not take a failure for success. Reads keep the status. */
export const customInstance = async <T>(url: string, options?: CustomInstanceOptions): Promise<T> => {
  const res = await answering<T>(url, options);
  const { status, data } = res as unknown as { status: number; data: unknown };
  const method = (options?.method ?? "GET").toUpperCase();
  if (method !== "GET" && (status < 200 || status >= 300)) {
    throw new HttpError(status, data);
  }
  return res;
};
