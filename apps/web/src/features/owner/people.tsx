"use client";

import { Star, UsersRound } from "lucide-react";
import Link from "next/link";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import {
  AccountStatusChip,
  AdminTable,
  BadgeChip,
  EmailChip,
  FilterSelect,
  FilterTabs,
  PagedBody,
  pageOf,
  pick,
  RoleChip,
  SearchBox,
  td,
  th,
  useUrlParams,
  When,
} from "@/features/admin/parts";
import { Avatar } from "@/features/creator/avatar";
import { fmt } from "@/i18n/format";
import type { PlatformPeopleQuery, PlatformPerson } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCount } from "@/lib/numbers";
import { usePeople } from "./api";
import { FilterRow, SectionHeader } from "./parts";

const ROLES = ["all", "brand", "creator"] as const;
const STATUSES = ["live", "active", "suspended", "deleted"] as const;
const BADGES = ["any", "yes", "no"] as const;
const SORTS = ["newest", "rating", "reports", "active"] as const;

export function personHref(id: string): string {
  return `/owner/people/${id}`;
}

/** "4.5" with the review count, or a quiet "No reviews". */
export function RatingCell({ rating }: { rating: PlatformPerson["rating"] }) {
  const t = usePrefs().t.owner.people;
  if (rating.average === null || rating.average === undefined) return <span className="whitespace-nowrap text-muted">{t.noRating}</span>;
  return (
    <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
      <Star className={cn("size-3.5", rating.average < 3 ? "text-danger" : "text-muted")} aria-hidden />
      <span className={cn("font-mono font-semibold tabular-nums", rating.average < 3 && "text-danger")}>
        {rating.average.toFixed(1)}
      </span>
      <span className="text-xs text-muted">({formatCount(rating.count)})</span>
    </span>
  );
}

/**
 * /owner/people: every brand and creator, searchable and filterable, with rating, reports and last
 * activity. Filters live in the URL; the list refreshes at most once a minute while the tab is visible.
 */
export function OwnerPeople() {
  const { t: all } = usePrefs();
  const t = all.owner.people;
  const url = useUrlParams();
  const q = url.get("q");
  const role = pick(url.get("role"), ROLES, "all");
  const status = pick(url.get("status"), STATUSES, "live");
  const badge = pick(url.get("badge"), BADGES, "any");
  const sort = pick(url.get("sort"), SORTS, "newest");
  const page = pageOf(url.get("page"));

  const query: PlatformPeopleQuery = { page };
  if (q) query.q = q;
  if (role !== "all") query.role = role;
  if (status !== "live") query.status = status;
  if (badge !== "any" && role !== "creator") query.verified = badge === "yes";
  if (sort !== "newest") query.sort = sort;
  const people = usePeople(query);
  const filtered = Boolean(q) || role !== "all" || status !== "live" || badge !== "any";

  return (
    <>
      <SectionHeader
        title={t.title}
        sub={t.sub}
        updatedAt={people.data ? people.dataUpdatedAt : undefined}
        fetching={people.isFetching}
      />
      <FilterRow>
        <SearchBox
          value={q}
          onCommit={(value) => url.set({ q: value || null })}
          label={t.search}
          placeholder={t.searchPlaceholder}
          className="w-full sm:w-72"
        />
        <FilterTabs
          label={t.role}
          value={role}
          options={ROLES.map((r) => ({ value: r, label: t.roles[r] ?? r }))}
          onChange={(r) => url.set({ role: r === "all" ? null : r, ...(r === "creator" ? { badge: null } : {}) })}
        />
        <FilterSelect
          label={t.status}
          value={status}
          options={STATUSES.map((s) => ({ value: s, label: t.statuses[s] ?? s }))}
          onChange={(s) => url.set({ status: s === "live" ? null : s })}
        />
        {role !== "creator" && (
          <FilterSelect
            label={t.badge}
            value={badge}
            options={BADGES.map((b) => ({ value: b, label: t.badges[b] ?? b }))}
            onChange={(b) => url.set({ badge: b === "any" ? null : b })}
          />
        )}
        <FilterSelect
          label={t.sort}
          value={sort}
          options={SORTS.map((s) => ({ value: s, label: t.sorts[s] ?? s }))}
          onChange={(s) => url.set({ sort: s === "newest" ? null : s })}
        />
      </FilterRow>

      <section className="box min-w-0 rounded-3xl p-5 md:p-6">
        <PagedBody
          query={people}
          onPage={(p) => url.set({ page: p }, "push")}
          empty={
            filtered ? (
              <EmptyState icon={<UsersRound />} title={t.none} body={t.noneBody} />
            ) : (
              <EmptyState icon={<UsersRound />} title={t.empty} body={t.emptyBody} />
            )
          }
        >
          {(data) => (
            <AdminTable
              caption={t.caption}
              minWidth="min-w-[62rem]"
              head={
                <>
                  <th scope="col" className={th}>{t.cols.person}</th>
                  <th scope="col" className={th}>{t.cols.role}</th>
                  <th scope="col" className={th}>{t.cols.status}</th>
                  <th scope="col" className={th}>{t.cols.rating}</th>
                  <th scope="col" className={cn(th, "text-right")}>{t.cols.reports}</th>
                  <th scope="col" className={cn(th, "text-right")}>{t.cols.sparks}</th>
                  <th scope="col" className={th}>{t.cols.active}</th>
                  <th scope="col" className={th}>{t.cols.joined}</th>
                </>
              }
            >
              {data.items.map((p) => (
                <PersonRow key={p.id} person={p} />
              ))}
            </AdminTable>
          )}
        </PagedBody>
      </section>
    </>
  );
}

function PersonRow({ person: p }: { person: PlatformPerson }) {
  const { t: all } = usePrefs();
  const t = all.owner.people;
  const secondary = p.deleted ? null : p.username && p.username !== p.display ? `@${p.username}` : p.email !== p.display ? p.email : null;
  return (
    <tr>
      <td className={cn(td, "max-w-[18rem]")}>
        <div className="flex min-w-0 items-start gap-3">
          <Avatar
            src={p.deleted ? null : p.profile_picture_url}
            name={p.display}
            className={cn("mt-0.5 size-9 text-sm", p.role === "brand" && "bg-chai")}
          />
          <div className="min-w-0">
            <Link
              href={personHref(p.id)}
              className={cn(
                "font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]",
                p.deleted && "text-muted line-through decoration-1",
              )}
            >
              {p.display}
            </Link>
            {secondary && <span className="block truncate text-xs text-muted">{secondary}</span>}
          </div>
        </div>
      </td>
      <td className={td}>
        <RoleChip role={p.role} />
      </td>
      <td className={td}>
        <div className="flex flex-wrap gap-1.5">
          <AccountStatusChip status={p.status} deleted={p.deleted} />
          {!p.deleted && p.email && <EmailChip verified={p.email_verified} />}
          {!p.deleted && p.role === "brand" && <BadgeChip verified={p.verified_brand} />}
        </div>
      </td>
      <td className={td}>
        <RatingCell rating={p.rating} />
      </td>
      <td className={cn(td, "text-right")}>
        {p.open_reports > 0 ? (
          <span className="whitespace-nowrap font-mono font-semibold tabular-nums text-danger">
            {fmt(t.openN, { n: formatCount(p.open_reports) })}
          </span>
        ) : (
          <span className="font-mono tabular-nums text-muted">{formatCount(p.reports_total)}</span>
        )}
      </td>
      <td className={cn(td, "text-right font-mono tabular-nums")}>
        {p.sparks === null || p.sparks === undefined ? <span className="text-muted">{all.owner.common.dash}</span> : formatCount(p.sparks)}
      </td>
      <td className={cn(td, "text-xs")}>
        <When iso={p.last_active_at} />
      </td>
      <td className={cn(td, "text-xs")}>
        <When iso={p.created_at} />
      </td>
    </tr>
  );
}
