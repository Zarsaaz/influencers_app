"use client";

import { Crown, Filter, ScrollText, X } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { fmt } from "@/i18n/format";
import type { AuditEntry, AuditQuery, JsonValue } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatSigned } from "@/lib/numbers";
import { useAdminAudit, useAdminUser } from "./api";
import { adminDealHref } from "./deals";
import { AdminTable, FilterSelect, PagedBody, UserCell, When, isUuid, pageOf, td, th, useUrlParams, userHref } from "./parts";

/** The actions the API records (SPEC §9), for the filter. */
const ACTIONS = [
  "report.create",
  "report.resolve",
  "user.suspend",
  "user.unsuspend",
  "brand.verify",
  "brand.unverify",
  "sparks.adjust",
  "deal.resolve",
  "user.message",
  "admin.create",
  "admin.delete",
  "admin.reset_password",
] as const;

const META_ORDER = ["delta", "balance", "from", "status", "reason", "note", "role"];

/** What an entry's `meta` says, as short labelled lines (known keys first, in a fixed order). */
export function AuditDetails({ entry }: { entry: AuditEntry }) {
  const { t: all } = usePrefs();
  const t = all.admin.audit;
  const meta = entry.meta ?? {};
  const keys = Object.keys(meta)
    .filter((k) => META_ORDER.includes(k) && meta[k] !== null && meta[k] !== "")
    .sort((a, b) => META_ORDER.indexOf(a) - META_ORDER.indexOf(b));
  if (!keys.length) return <span className="text-muted">{all.admin.common.dash}</span>;

  const value = (key: string, raw: JsonValue | undefined): ReactNode => {
    if (key === "delta" && typeof raw === "number") return <span className="font-mono font-semibold">{formatSigned(raw)}</span>;
    if (key === "balance" && typeof raw === "number") return <span className="font-mono">{raw}</span>;
    if ((key === "status" || key === "from") && typeof raw === "string") {
      return all.admin.reports.statuses[raw] ?? all.deal.statuses[raw] ?? raw;
    }
    if (key === "reason" && typeof raw === "string") return all.report.reasons[raw] ?? raw;
    if (key === "role" && typeof raw === "string") return all.admin.common.roles[raw] ?? raw;
    return typeof raw === "string" ? raw : JSON.stringify(raw);
  };

  return (
    <dl className="space-y-0.5 text-xs leading-relaxed">
      {keys.map((k) => (
        <div key={k} className="flex gap-1.5">
          <dt className="shrink-0 text-muted">{t.meta[k] ?? k}:</dt>
          <dd className="min-w-0 whitespace-pre-line [overflow-wrap:anywhere]">{value(k, meta[k])}</dd>
        </div>
      ))}
    </dl>
  );
}

/** The thing an entry is about: a user (their admin page) or a deal (its admin page). */
export function AuditTarget({ entry }: { entry: AuditEntry }) {
  const { t: all } = usePrefs();
  const t = all.admin.audit;
  if (entry.target_user) return <UserCell user={entry.target_user} showRole />;
  if (entry.target_type === "deal" && entry.target_id) {
    return (
      <Link href={adminDealHref(entry.target_id)} className="font-semibold underline-offset-4 hover:underline">
        {t.targets.deal} <span className="font-mono text-xs">{entry.target_id.slice(0, 8)}</span>
      </Link>
    );
  }
  if (entry.target_type) {
    return (
      <span>
        {t.targets[entry.target_type] ?? entry.target_type}
        {entry.target_id && <span className="ml-1 font-mono text-xs text-muted">{entry.target_id.slice(0, 8)}</span>}
      </span>
    );
  }
  return <span className="text-muted">{all.admin.common.dash}</span>;
}

/** /admin/audit (`GET /admin/audit?actor&action&page`): who did what, newest first. */
export function AdminAuditView() {
  const { t: all } = usePrefs();
  const t = all.admin.audit;
  const c = all.admin.common;
  const { get, set } = useUrlParams();
  const action = (ACTIONS as readonly string[]).includes(get("action")) ? get("action") : "";
  const actor = isUuid(get("actor")) ? get("actor") : "";
  // `?target=<user id>` (from a user's admin page): entries about that user.
  const target = isUuid(get("target")) ? get("target") : "";
  const page = pageOf(get("page"));
  const query: AuditQuery = { page };
  if (action) query.action = action;
  if (actor) query.actor = actor;
  if (target) {
    query.target_type = "user";
    query.target_id = target;
  }
  const audit = useAdminAudit(query);

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <section className="box @container rounded-3xl p-5 md:p-6">
        <div className="flex flex-wrap items-center gap-3">
          <FilterSelect
            label={t.actionLabel}
            value={action}
            onChange={(v) => set({ action: v }, "push")}
            options={[{ value: "", label: c.all }, ...ACTIONS.map((a) => ({ value: a, label: t.actions[a] ?? a }))]}
          />
          {actor && <UserChip id={actor} template={t.actorFilter} onClear={() => set({ actor: null }, "push")} />}
          {target && <UserChip id={target} template={t.targetFilter} onClear={() => set({ target: null }, "push")} />}
        </div>
        <div className="mt-4">
          <PagedBody
            query={audit}
            onPage={(p) => set({ page: p }, "push")}
            empty={<EmptyState icon={<ScrollText />} title={t.emptyTitle} body={t.emptyBody} />}
          >
            {(data) => (
              <AdminTable
                caption={t.caption}
                minWidth="min-w-[58rem]"
                head={
                  <>
                    <th scope="col" className={th}>{t.cols.when}</th>
                    <th scope="col" className={th}>{t.cols.actor}</th>
                    <th scope="col" className={th}>{t.cols.action}</th>
                    <th scope="col" className={th}>{t.cols.target}</th>
                    <th scope="col" className={th}>{t.cols.details}</th>
                  </>
                }
              >
                {data.items.map((e) => (
                  <tr key={e.id}>
                    <td className={td}>
                      <When iso={e.created_at} />
                    </td>
                    <td className={cn(td, "max-w-[13rem]")}>
                      {e.actor ? (
                        <div className="flex items-start gap-1">
                          <UserCell user={e.actor} showRole />
                          {!actor && (
                            <button
                              type="button"
                              onClick={() => set({ actor: e.actor?.id ?? null }, "push")}
                              aria-label={fmt(t.onlyActor, { name: e.actor.display })}
                              title={fmt(t.onlyActor, { name: e.actor.display })}
                              className="tap-target relative -my-1 grid size-8 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg"
                            >
                              <Filter className="size-3.5" aria-hidden />
                            </button>
                          )}
                        </div>
                      ) : e.by_owner ? (
                        // The platform owner, acting from the owner console (no user account behind it).
                        <span className="inline-flex items-center gap-1.5 font-semibold">
                          <Crown className="size-3.5 text-accent-text" aria-hidden /> {t.owner}
                        </span>
                      ) : (
                        <span className="text-muted">{t.system}</span>
                      )}
                    </td>
                    <td className={cn(td, "whitespace-nowrap")}>
                      <span className="font-semibold">{t.actions[e.action] ?? e.action}</span>
                      <span className="block font-mono text-xs text-muted">{e.action}</span>
                    </td>
                    <td className={cn(td, "max-w-[13rem]")}>
                      <AuditTarget entry={e} />
                    </td>
                    <td className={cn(td, "max-w-[22rem]")}>
                      <AuditDetails entry={e} />
                    </td>
                  </tr>
                ))}
              </AdminTable>
            )}
          </PagedBody>
        </div>
      </section>
    </>
  );
}

/** "By Ali ×" / "About Chai Co. ×": a user filter, named from their (usually cached) admin record. */
function UserChip({ id, template, onClear }: { id: string; template: string; onClear: () => void }) {
  const t = usePrefs().t.admin.audit;
  const user = useAdminUser(id);
  const name = user.data?.user.display ?? id.slice(0, 8);
  return (
    <span className="inline-flex h-11 items-center gap-1 rounded-full border-2 border-ink bg-lilac pl-4 pr-1 text-sm font-semibold text-ink">
      <Link href={userHref(id)} className="underline-offset-4 hover:underline">
        {fmt(template, { name })}
      </Link>
      <button type="button" onClick={onClear} aria-label={t.clearFilter} className="tap-target relative grid size-9 place-items-center rounded-full transition-colors hover:bg-ink/10">
        <X className="size-4" aria-hidden />
      </button>
    </span>
  );
}
