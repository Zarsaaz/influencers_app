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

  constructor(status: number, problem: Problem) {
    super(problem.detail || problem.code);
    this.name = "ApiError";
    this.status = status;
    this.problem = problem;
  }

  get code() {
    return this.problem.code;
  }
}

function isProblem(value: unknown): value is Problem {
  return typeof value === "object" && value !== null && typeof (value as { code?: unknown }).code === "string";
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
    throw new ApiError(response.status, isProblem(error) ? error : fallbackProblem(response.status));
  }
  return data as T;
}
