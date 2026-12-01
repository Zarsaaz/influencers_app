/**
 * Types derived from the generated OpenAPI schema (`pnpm gen:api`). Never hand-write API shapes:
 * pick them out of `paths` / `components` here so a backend change surfaces as a type error.
 */
import type { components, paths } from "./schema";

type JsonBody<T> = T extends { content: { "application/json": infer B } } ? B : never;

/** The signed-in user, as returned by `GET /api/v1/me`. */
export type Me = JsonBody<paths["/api/v1/me"]["get"]["responses"][200]>;
export type Role = Me["user"]["role"];

/** RFC 9457 problem+json body. Clients branch on `code`. */
export type Problem = components["schemas"]["Problem"];
export type ProblemFieldError = components["schemas"]["ProblemFieldError"];
