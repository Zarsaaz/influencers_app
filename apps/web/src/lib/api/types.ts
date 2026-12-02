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

/** The brand's own profile (`Me.brand_profile`); `verified_at` is set by an admin (badge). */
export type BrandProfile = components["schemas"]["BrandProfile"];
/** `PATCH /api/v1/me/brand-profile` body. Omitted = unchanged, `null` (or blank) = cleared. */
export type BrandProfileInput = JsonBody<paths["/api/v1/me/brand-profile"]["patch"]["requestBody"]>;

/** A currently active pass in `Me.passes`. */
export type Pass = Me["passes"][number];
/** Something a user can buy (`GET /options` products), prices in paisa. */
export type Product = Options["products"][number];

/** `GET /api/v1/creators` (brands only): one `Page<CreatorCard>` of discovery results. */
export type CreatorPage = JsonBody<paths["/api/v1/creators"]["get"]["responses"][200]>;
export type CreatorCard = CreatorPage["items"][number];
export type CreatorCardReason = CreatorCard["top_reasons"][number];
/** Real-ness band: `high` ≥ 75, `medium` 50 to 74, `low` < 50. */
export type RealnessBand = NonNullable<CreatorCard["band"]>;
/** Query string of `GET /api/v1/creators` (filters, sort and paging). */
export type DiscoverQuery = NonNullable<paths["/api/v1/creators"]["get"]["parameters"]["query"]>;

/** `GET /api/v1/billing/summary`: Sparks balance, active passes and what this role may buy. */
export type BillingSummary = JsonBody<paths["/api/v1/billing/summary"]["get"]["responses"][200]>;
/** `POST /api/v1/billing/checkout` body and its `{order_id, action}` answer. */
export type CheckoutRequest = JsonBody<paths["/api/v1/billing/checkout"]["post"]["requestBody"]>;
export type CheckoutResponse = JsonBody<paths["/api/v1/billing/checkout"]["post"]["responses"][201]>;
/** Where to send the buyer: navigate (`GET`) or auto-submit a hidden form (`POST`). */
export type CheckoutAction = CheckoutResponse["action"];
export type PaymentMethod = CheckoutRequest["method"];
/** One purchase (`GET /api/v1/billing/orders/{id}`), amounts in paisa. */
export type Order = JsonBody<paths["/api/v1/billing/orders/{id}"]["get"]["responses"][200]>;
export type OrderStatus = Order["status"];
/** `GET /api/v1/billing/orders`: one `Page<Order>`, newest first. */
export type OrderPage = JsonBody<paths["/api/v1/billing/orders"]["get"]["responses"][200]>;
/** `GET /api/v1/billing/ledger`: one `Page<LedgerItem>` of Spark changes, newest first. */
export type LedgerPage = JsonBody<paths["/api/v1/billing/ledger"]["get"]["responses"][200]>;
export type LedgerEntry = LedgerPage["items"][number];
export type LedgerReason = LedgerEntry["reason"];
export type PassKind = Pass["kind"];

/** `GET /api/v1/deals/{id}`: one deal as the viewer sees it (`viewer_role`, `allowed_actions`, chat, timeline). */
export type Deal = JsonBody<paths["/api/v1/deals/{id}"]["get"]["responses"][200]>;
export type DealStatus = Deal["status"];
/** A transition the viewer may trigger now: the URL segment of `POST /deals/{id}/{action}`. */
export type DealAction = Deal["allowed_actions"][number];
/** Which side of the deal the viewer (or a message's sender) is on. */
export type DealSide = Deal["viewer_role"];
export type Deliverable = Deal["deliverables"][number];
export type DeliverableKind = Deliverable["kind"];
export type Compensation = Deal["compensation"];
export type PaysOnTime = Deal["brand"]["pays_on_time"];
export type TimelineEvent = Deal["timeline"][number];
export type ChatState = Deal["chat"];
/** `GET /api/v1/deals`: one `Page<DealSummary>`, newest activity first. */
export type DealPage = JsonBody<paths["/api/v1/deals"]["get"]["responses"][200]>;
export type DealSummary = DealPage["items"][number];
export type DealListQuery = NonNullable<paths["/api/v1/deals"]["get"]["parameters"]["query"]>;
/** `POST /api/v1/deals` body (the brand's offer); money in paisa, dates `YYYY-MM-DD` (Asia/Karachi). */
export type OfferInput = JsonBody<paths["/api/v1/deals"]["post"]["requestBody"]>;
/** `GET /api/v1/deals/{id}/messages`. */
export type MessageList = JsonBody<paths["/api/v1/deals/{id}/messages"]["get"]["responses"][200]>;
export type Message = JsonBody<paths["/api/v1/deals/{id}/messages"]["post"]["responses"][201]>;

/** `GET /api/v1/notifications`: one `Page<Notification>`, newest first. */
export type NotificationPage = JsonBody<paths["/api/v1/notifications"]["get"]["responses"][200]>;
export type Notification = NotificationPage["items"][number];
export type UnreadCount = JsonBody<paths["/api/v1/notifications/unread-count"]["get"]["responses"][200]>;

/** A party's stars from the reviews it received (`average` is `null` without reviews). */
export type Rating = components["schemas"]["Rating"];
/** What post verification recorded when the creator submitted (likes, comments, thumbnail). */
export type PostMetrics = NonNullable<Deal["post_metrics"]>;
/** A review on a completed deal (`reviewer_role` wrote it about the other side). */
export type Review = Deal["reviews"][number];
/** `POST /api/v1/deals/{id}/review` body. */
export type ReviewInput = JsonBody<paths["/api/v1/deals/{id}/review"]["post"]["requestBody"]>;
/** `GET /api/v1/deals/counts`: deals per list tab. */
export type DealCounts = JsonBody<paths["/api/v1/deals/counts"]["get"]["responses"][200]>;
/** `GET /api/v1/me/earnings` (creators): totals in paisa and the last 6 months. */
export type Earnings = JsonBody<paths["/api/v1/me/earnings"]["get"]["responses"][200]>;
export type MonthlyEarnings = Earnings["by_month"][number];
/** `GET /api/v1/brands/{id}`: a brand's profile and track record (signed-in users). */
export type PublicBrand = JsonBody<paths["/api/v1/brands/{id}"]["get"]["responses"][200]>;
export type BrandReview = PublicBrand["recent_reviews"][number];

/** `GET /api/v1/campaigns`: creators get open campaigns, brands their own (`Page<Campaign>`). */
export type CampaignPage = JsonBody<paths["/api/v1/campaigns"]["get"]["responses"][200]>;
export type CampaignListQuery = NonNullable<paths["/api/v1/campaigns"]["get"]["parameters"]["query"]>;
/** `GET /api/v1/campaigns/{id}`: one campaign as the viewer sees it (counts for its brand, `my_application` for creators). */
export type Campaign = JsonBody<paths["/api/v1/campaigns/{id}"]["get"]["responses"][200]>;
export type CampaignStatus = Campaign["status"];
export type CampaignBrand = Campaign["brand"];
export type ApplicantCounts = NonNullable<Campaign["applicant_counts"]>;
/** The viewing creator's application on a campaign. */
export type CampaignApplicationRef = NonNullable<Campaign["my_application"]>;
/** `POST /api/v1/campaigns` body; money in paisa, `deadline` = last day to apply (Asia/Karachi). */
export type CampaignInput = JsonBody<paths["/api/v1/campaigns"]["post"]["requestBody"]>;
/** `PATCH /api/v1/campaigns/{id}` body: only what changes; `status` closes or reopens. */
export type CampaignUpdate = JsonBody<paths["/api/v1/campaigns/{id}"]["patch"]["requestBody"]>;
/** `GET /api/v1/campaigns/{id}/applications` (the campaign's brand): one `Page<Application>`. */
export type ApplicationPage = JsonBody<paths["/api/v1/campaigns/{id}/applications"]["get"]["responses"][200]>;
export type Application = ApplicationPage["items"][number];
export type ApplicationStatus = Application["status"];
/** What the brand may do next: the URL segment of `POST /applications/{id}/{action}`. */
export type ApplicationAction = Application["allowed_actions"][number];
/** The applicant: their discovery card details. */
export type Applicant = Application["creator"];
/** `GET /api/v1/me/applications` (creators): one page of applications plus this month's quota. */
export type MyApplications = JsonBody<paths["/api/v1/me/applications"]["get"]["responses"][200]>;
export type MyApplication = MyApplications["items"][number];
export type ApplicationQuota = MyApplications["quota"];

/** `POST /api/v1/reports` body: report a brand or creator (optionally about one of your deals). */
export type ReportInput = JsonBody<paths["/api/v1/reports"]["post"]["requestBody"]>;
export type ReportReason = ReportInput["reason"];
/** The stored report, as its author gets it back. */
export type Report = JsonBody<paths["/api/v1/reports"]["post"]["responses"][201]>;

/** `GET /api/v1/admin/stats`: platform totals for the admin overview. */
export type AdminStats = JsonBody<paths["/api/v1/admin/stats"]["get"]["responses"][200]>;
export type AdminDealStatusCounts = AdminStats["deals"]["by_status"];
/** `GET /api/v1/admin/users`: one `Page<AdminUser>`, newest first. */
export type AdminUserPage = JsonBody<paths["/api/v1/admin/users"]["get"]["responses"][200]>;
export type AdminUser = AdminUserPage["items"][number];
export type AdminUserQuery = NonNullable<paths["/api/v1/admin/users"]["get"]["parameters"]["query"]>;
export type AccountStatus = AdminUser["status"];
/** `GET /api/v1/admin/users/{id}`: one account in full (profile, wallet, passes, deals, reports, audit). */
export type AdminUserDetail = JsonBody<paths["/api/v1/admin/users/{id}"]["get"]["responses"][200]>;
export type AdminDealCounts = AdminUserDetail["deal_counts"];
/** Who someone is in admin lists (reporters, buyers, deal sides, audit actors). */
export type UserRef = AdminReport["reporter"];
/** `POST /api/v1/admin/users/{id}/sparks` body and result (the new balance). */
export type SparksAdjustment = JsonBody<paths["/api/v1/admin/users/{id}/sparks"]["post"]["requestBody"]>;
export type SparksAdjusted = JsonBody<paths["/api/v1/admin/users/{id}/sparks"]["post"]["responses"][200]>;
/** `GET /api/v1/admin/reports`: one `Page<AdminReport>`. */
export type AdminReportPage = JsonBody<paths["/api/v1/admin/reports"]["get"]["responses"][200]>;
export type AdminReport = AdminReportPage["items"][number];
export type ReportStatus = AdminReport["status"];
/** How an admin closes a report. */
export type ReportOutcome = "resolved" | "dismissed";
/** `POST /api/v1/admin/reports/{id}/resolve` body (the schema types `status` as any string; the API accepts these two). */
export type ReportResolution = Omit<JsonBody<paths["/api/v1/admin/reports/{id}/resolve"]["post"]["requestBody"]>, "status"> & {
  status: ReportOutcome;
};
/** `GET /api/v1/admin/orders`: one `Page<AdminOrder>`, newest first. */
export type AdminOrderPage = JsonBody<paths["/api/v1/admin/orders"]["get"]["responses"][200]>;
export type AdminOrder = AdminOrderPage["items"][number];
/** `GET /api/v1/admin/deals`: one `Page<AdminDeal>`. */
export type AdminDealPage = JsonBody<paths["/api/v1/admin/deals"]["get"]["responses"][200]>;
export type AdminDeal = AdminDealPage["items"][number];
export type AdminDealQuery = NonNullable<paths["/api/v1/admin/deals"]["get"]["parameters"]["query"]>;
/** `GET /api/v1/admin/deals/{id}`: the deal as its brand sees it (no actions), its reports and chat size. */
export type AdminDealDetail = JsonBody<paths["/api/v1/admin/deals/{id}"]["get"]["responses"][200]>;
/** How an admin closes a disputed deal. */
export type DisputeOutcome = Extract<DealStatus, "completed" | "cancelled">;
/** `POST /api/v1/admin/deals/{id}/resolve` body: close a disputed deal (`status` narrowed as for reports). */
export type DisputeResolution = Omit<JsonBody<paths["/api/v1/admin/deals/{id}/resolve"]["post"]["requestBody"]>, "status"> & {
  status: DisputeOutcome;
};
/** `GET /api/v1/admin/audit`: one `Page<AuditEntry>`, newest first. */
export type AuditPage = JsonBody<paths["/api/v1/admin/audit"]["get"]["responses"][200]>;
/** A JSON value, for the API's free-form fields. */
export type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };
/**
 * One audit log entry. `meta` is free-form JSON (reason, note, delta, …); the generated schema says
 * `Record<string, never>`, which reads as "nothing", so it is retyped here.
 */
export type AuditEntry = Omit<AuditPage["items"][number], "meta"> & { meta: { [key: string]: JsonValue } | null };
export type AuditQuery = NonNullable<paths["/api/v1/admin/audit"]["get"]["parameters"]["query"]>;

/** Owner console (SPEC §17), `/api/v1/platform/*`: owner session only. */
export type OwnerSignedIn = JsonBody<paths["/api/v1/platform/me"]["get"]["responses"][200]>;
export type OwnerSignInRequest = JsonBody<paths["/api/v1/platform/signin"]["post"]["requestBody"]>;
/** `GET /platform/overview`: headline numbers, the last 7 days' series and API health. */
export type PlatformOverview = JsonBody<paths["/api/v1/platform/overview"]["get"]["responses"][200]>;
export type PlatformApiHealth = PlatformOverview["api_health"];
/** `GET /platform/money?range`: revenue per day and by product/method, order outcomes, latest paid orders. */
export type PlatformMoney = JsonBody<paths["/api/v1/platform/money"]["get"]["responses"][200]>;
export type PlatformMoneyQuery = NonNullable<paths["/api/v1/platform/money"]["get"]["parameters"]["query"]>;
/** `GET /platform/users?range`: sign-ups per day by role and the latest sign-ups. */
export type PlatformUsers = JsonBody<paths["/api/v1/platform/users"]["get"]["responses"][200]>;
/** `GET /platform/traffic?range&granularity`: page views, visitors, API load and errors per bucket. */
export type PlatformTraffic = JsonBody<paths["/api/v1/platform/traffic"]["get"]["responses"][200]>;
export type PlatformTrafficQuery = NonNullable<paths["/api/v1/platform/traffic"]["get"]["parameters"]["query"]>;
/** `GET /platform/activity?kind&before`: one page of the event feed, newest first. */
export type PlatformActivity = JsonBody<paths["/api/v1/platform/activity"]["get"]["responses"][200]>;
export type PlatformActivityItem = PlatformActivity["items"][number];
/** `GET /platform/logs?level&q&before`: one page of captured WARN/ERROR lines, newest first. */
export type PlatformLogs = JsonBody<paths["/api/v1/platform/logs"]["get"]["responses"][200]>;
export type PlatformLogItem = PlatformLogs["items"][number];
/** `GET /platform/system`: dependency health, build, providers, analytics and log capture, job runs. */
export type PlatformSystem = JsonBody<paths["/api/v1/platform/system"]["get"]["responses"][200]>;
export type PlatformJob = PlatformSystem["jobs"][number];
/** `POST /api/v1/t` body (the page-view beacon sends it as `text/plain`). */
export type PageViewRequest = JsonBody<paths["/api/v1/t"]["post"]["requestBody"]>;

/** Owner console people (C11): `GET /platform/people` (brands and creators), newest first by default. */
export type PlatformPeoplePage = JsonBody<paths["/api/v1/platform/people"]["get"]["responses"][200]>;
export type PlatformPerson = components["schemas"]["PlatformPerson"];
export type PlatformPeopleQuery = NonNullable<paths["/api/v1/platform/people"]["get"]["parameters"]["query"]>;
/** `GET /platform/users/{id}`: one brand or creator in full, with the actions possible now. */
export type PlatformPersonDetail = components["schemas"]["PlatformPersonDetail"];
export type PlatformPersonActions = components["schemas"]["PlatformPersonActions"];
export type PlatformPersonDeal = components["schemas"]["PlatformPersonDeal"];
export type PlatformPersonDealsPage = JsonBody<paths["/api/v1/platform/users/{id}/deals"]["get"]["responses"][200]>;
export type PlatformReceivedReview = components["schemas"]["PlatformReceivedReview"];
export type PlatformPersonOrder = components["schemas"]["PlatformPersonOrder"];
/** `GET /platform/users/{id}/activity?before&limit`: one page of the person's timeline. */
export type PlatformPersonActivity = components["schemas"]["PlatformPersonActivity"];
export type PlatformPersonEvent = components["schemas"]["PlatformPersonEvent"];
/** A message the owner sent (`GET /platform/users/{id}/messages`, `POST` answers one). */
export type PlatformOwnerMessage = components["schemas"]["PlatformOwnerMessage"];
export type PlatformMessagesPage = JsonBody<paths["/api/v1/platform/users/{id}/messages"]["get"]["responses"][200]>;
export type PlatformMessageKind = components["schemas"]["PlatformMessageKind"];
export type PlatformMessageRequest = JsonBody<paths["/api/v1/platform/users/{id}/messages"]["post"]["requestBody"]>;
/** Moderation admins (`GET /platform/admins`) and `POST /platform/admins {email, password}`. */
export type PlatformAdmin = components["schemas"]["PlatformAdmin"];
export type PlatformCreateAdminRequest = JsonBody<paths["/api/v1/platform/admins"]["post"]["requestBody"]>;
