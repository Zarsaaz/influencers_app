import createClient from "openapi-fetch";
import type { paths } from "./schema";
import type { Problem } from "./types";

/**
 * Browser client. Always same-origin: Next.js rewrites `/api/*` to the Rust API, so the
 * `dp_session` cookie stays first-party and the browser adds `Origin` for the API's CSRF check.
 */
export const api = createClient<paths>({ baseUrl: "", credentials: "same-origin" });

/** A failed API call. `problem.code` is the stable machine-readable reason. */
export class ApiError extends Error {
  readonly status: number;
  readonly problem: Problem;
  /** Seconds from a `Retry-After` header (429 / 503), or null when the API sent none. */
  readonly retryAfter: number | null;

  constructor(status: number, problem: Problem, retryAfter: number | null = null) {
    super(problem.detail || problem.code);
    this.name = "ApiError";
    this.status = status;
    this.problem = problem;
    this.retryAfter = retryAfter;
  }

  get code() {
    return this.problem.code;
  }
}

function isProblem(value: unknown): value is Problem {
  return typeof value === "object" && value !== null && typeof (value as { code?: unknown }).code === "string";
}

/** `Retry-After` is either delta-seconds or an HTTP date. */
function parseRetryAfter(value: string | null): number | null {
  if (!value) return null;
  if (/^\d+$/.test(value.trim())) return Number(value.trim());
  const at = Date.parse(value);
  return Number.isNaN(at) ? null : Math.max(0, Math.ceil((at - Date.now()) / 1000));
}

function fallbackProblem(status: number): Problem {
  const code = status === 0 ? "network_error" : status >= 500 ? "service_unavailable" : "internal_error";
  return { type: "about:blank", title: "Error", status, detail: "", code };
}

/**
 * Runs an openapi-fetch call and returns `data`, or throws `ApiError` (also for network failures
 * and non-JSON error pages), so TanStack Query sees a single error type.
 */
export async function unwrap<T>(
  call: Promise<{ data?: T; error?: unknown; response: Response }>,
): Promise<T> {
  let result: { data?: T; error?: unknown; response: Response };
  try {
    result = await call;
  } catch {
    throw new ApiError(0, fallbackProblem(0));
  }
  const { data, error, response } = result;
  if (!response.ok) {
    throw new ApiError(
      response.status,
      isProblem(error) ? error : fallbackProblem(response.status),
      parseRetryAfter(response.headers.get("retry-after")),
    );
  }
  return data as T;
}
