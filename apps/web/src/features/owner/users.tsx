"use client";

import { UserPlus } from "lucide-react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { AccountStatusChip, AdminTable, pick, RoleChip, td, th, useUrlParams, When } from "@/features/admin/parts";
import { fmt } from "@/i18n/format";
import { cn } from "@/lib/cn";
import { formatCount } from "@/lib/numbers";
import { useUsers } from "./api";
import { TimeChart, type Series } from "./charts";
import { bucketLong, bucketTick } from "./format";
import { MONEY_RANGES } from "./money";
import { FilterRow, LoadFailed, Refetching, Section, SectionHeader, SectionSkeleton, Segmented } from "./parts";
import type { PlatformUsers as UsersData } from "@/lib/api/types";

/** /owner/users?range=: signups per day by role, and the newest accounts. */
export function OwnerUsers() {
  const { t: all } = usePrefs();
  const t = all.owner.users;
  const c = all.owner.common;
  const url = useUrlParams();
  const range = pick(url.get("range"), MONEY_RANGES, "30d");
  const query = useUsers(range);
  const data = query.data;

  return (
    <>
      <SectionHeader title={t.title} sub={t.sub} updatedAt={data ? query.dataUpdatedAt : undefined} fetching={query.isFetching} />
      <FilterRow>
        <Segmented
          label={c.range}
          value={range}
          options={MONEY_RANGES.map((r) => ({ value: r, label: c.ranges[r] ?? r }))}
          onChange={(r) => url.set({ range: r === "30d" ? null : r })}
        />
      </FilterRow>
      {query.isPending ? (
        <SectionSkeleton blocks={2} />
      ) : query.isError || !data ? (
        <LoadFailed onRetry={() => query.refetch()} />
      ) : (
        <Refetching active={query.isPlaceholderData}>
          <UsersBody data={data} />
        </Refetching>
      )}
    </>
  );
}

function UsersBody({ data }: { data: UsersData }) {
  const { t: all } = usePrefs();
  const t = all.owner.users;
  const roles = all.owner.overview.byRole;
  // Fixed slots per role, so a role keeps its colour whatever the range holds.
  const series: Series[] = [
    { key: "creators", label: roles.creator ?? "Creators", color: "var(--chart-1)", values: data.daily.map((d) => d.creators) },
    { key: "brands", label: roles.brand ?? "Brands", color: "var(--chart-2)", values: data.daily.map((d) => d.brands) },
  ];
  if (data.daily.some((d) => d.admins > 0)) {
    series.push({ key: "admins", label: roles.admin ?? "Admins", color: "var(--chart-3)", values: data.daily.map((d) => d.admins) });
  }

  return (
    <div className="flex flex-col gap-6">
      <section className="box rounded-3xl p-5 md:p-6">
        <TimeChart
          headingLevel="h2"
          title={t.signups}
          summary={<p className="font-mono text-2xl font-semibold">{fmt(t.signupsTotal, { n: formatCount(data.totals.total) })}</p>}
          kind="bar"
          x={data.daily.map((d) => d.day)}
          series={series}
          xTick={(k) => bucketTick(k)}
          xLong={bucketLong}
        />
      </section>

      <Section title={t.latest}>
        {data.latest.length === 0 ? (
          <EmptyState icon={<UserPlus />} title={t.none} body={t.noneBody} />
        ) : (
          <AdminTable
            caption={t.latest}
            minWidth="min-w-[40rem]"
            head={
              <>
                <th scope="col" className={th}>{t.cols.when}</th>
                <th scope="col" className={th}>{t.cols.user}</th>
                <th scope="col" className={th}>{t.cols.role}</th>
                <th scope="col" className={th}>{t.cols.status}</th>
                <th scope="col" className={th}>{t.cols.email}</th>
              </>
            }
          >
            {data.latest.map((u) => (
              <tr key={u.id}>
                <td className={cn(td, "text-xs")}><When iso={u.created_at} /></td>
                <td className={td}>
                  <span className={cn("block font-semibold [overflow-wrap:anywhere]", u.deleted && "text-muted line-through")}>
                    {u.deleted ? all.admin.common.deletedAccount : (u.display ?? all.admin.common.dash)}
                  </span>
                  {u.username && u.username !== u.display && <span className="block text-xs text-muted">@{u.username}</span>}
                </td>
                <td className={td}><RoleChip role={u.role} /></td>
                <td className={td}><AccountStatusChip status={u.status} deleted={u.deleted} /></td>
                <td className={cn(td, "whitespace-nowrap text-sm", u.email_verified ? "" : "text-muted")}>
                  {u.email_verified ? t.emailVerified : t.emailUnverified}
                </td>
              </tr>
            ))}
          </AdminTable>
        )}
      </Section>
    </div>
  );
}
