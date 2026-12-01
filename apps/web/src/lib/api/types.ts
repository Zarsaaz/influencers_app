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

/** `GET /api/v1/options`: niches, cities, products and deliverable kinds (labels in en + ur). */
export type Options = JsonBody<paths["/api/v1/options"]["get"]["responses"][200]>;
export type OptionItem = components["schemas"]["OptionItem"];

/** `GET /api/v1/me/creator-stats`: chart snapshots, the Real-ness breakdown and recent media. */
export type CreatorStats = JsonBody<paths["/api/v1/me/creator-stats"]["get"]["responses"][200]>;
export type Snapshot = CreatorStats["snapshots"][number];
export type IgMedia = components["schemas"]["CreatorMedia"];

/** Real-ness estimate (SPEC §5) with its factor breakdown and reasons. */
export type RealnessBreakdown = components["schemas"]["Realness"];
export type RealnessFactor = components["schemas"]["Factor"];
export type RealnessReason = components["schemas"]["Reason"];

/** `PATCH /api/v1/me/creator-profile` body. Omitted = unchanged, `null` = cleared. */
export type CreatorProfileInput = JsonBody<paths["/api/v1/me/creator-profile"]["patch"]["requestBody"]>;

/** `GET /api/v1/creators/{username}`: the public media kit (`rates` only for signed-in brands). */
export type PublicCreator = JsonBody<paths["/api/v1/creators/{username}"]["get"]["responses"][200]>;
