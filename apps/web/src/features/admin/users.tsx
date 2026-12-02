"use client";

import { UsersRound } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useCallback } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import type { AdminUser, AdminUserQuery } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCount, formatKarachiDate } from "@/lib/numbers";
import { useAdminUsers } from "./api";
import {
  AccountStatusChip,
  AdminTable,
  BadgeChip,
  EmailChip,
  FilterSelect,
  PagedBody,
  RoleChip,
  SearchBox,
  When,
  pageOf,
  pick,
  td,
  th,
  useUrlParams,
  userHref,
} from "./parts";

const ROLES = ["", "creator", "brand", "admin"] as const;
const STATUSES = ["", "active", "suspended"] as const;

/** Primary and secondary line for an account: the creator's name or the brand, then @username or email. */
export function userLines(u: Pick<AdminUser, "display" | "creator_name" | "username" | "email" | "deleted_at">, deleted: string) {
  if (u.deleted_at) return { primary: deleted, secondary: null };
  return { primary: u.creator_name || u.display, secondary: u.username ? `@${u.username}` : u.email };
}

/** /admin/users (SPEC §9 `GET /admin/users`): search and role/status filters, all in the URL. */
export function AdminUsersView() {
  const { t: all } = usePrefs();
  const t = all.admin.users;
  const c = all.admin.common;
  const { get, set } = useUrlParams();
  const q = get("q");
  const role = pick(get("role"), ROLES, "");
  const status = pick(get("status"), STATUSES, "");
  const page = pageOf(get("page"));
  const query: AdminUserQuery = { page };
  if (q) query.q = q;
  if (role) query.role = role;
  if (status) query.status = status;
  const users = useAdminUsers(query);
  const filtered = Boolean(q || role || status);
  const onSearch = useCallback((value: string) => set({ q: value }), [set]);

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <section className="box @container rounded-3xl p-5 md:p-6">
        <div className="flex flex-wrap items-center gap-3">
          <SearchBox
            value={q}
            onCommit={onSearch}
            label={t.searchLabel}
            placeholder={t.searchPlaceholder}
            className="w-full @2xl:w-80"
          />
          <FilterSelect
            label={t.roleLabel}
            value={role}
            onChange={(v) => set({ role: v }, "push")}
            options={ROLES.map((r) => ({ value: r, label: r ? (c.roles[r] ?? r) : c.all }))}
          />
          <FilterSelect
            label={t.statusLabel}
            value={status}
            onChange={(v) => set({ status: v }, "push")}
            options={STATUSES.map((s) => ({ value: s, label: s ? (c.statuses[s] ?? s) : c.all }))}
          />
          {filtered && (
            <button type="button" onClick={() => set({ q: null, role: null, status: null }, "push")} className={buttonClasses("ghost", "sm")}>
              {c.clear}
            </button>
          )}
        </div>
        <p className="mt-3 max-w-[75ch] text-xs leading-relaxed text-muted">{t.legend}</p>
        <div className="mt-4">
          <PagedBody
            query={users}
            onPage={(p) => set({ page: p }, "push")}
            empty={<EmptyState icon={<UsersRound />} title={t.emptyTitle} body={t.emptyBody} />}
          >
            {(data) => <UsersTable items={data.items} />}
          </PagedBody>
        </div>
      </section>
    </>
  );
}

function UsersTable({ items }: { items: AdminUser[] }) {
  const { t: all } = usePrefs();
  const t = all.admin.users;
  const c = all.admin.common;
  const router = useRouter();
  return (
    <AdminTable
      caption={t.caption}
      minWidth="min-w-[62rem]"
      head={
        <>
          <th scope="col" className={th}>{t.cols.user}</th>
          <th scope="col" className={th}>{t.cols.role}</th>
          <th scope="col" className={th}>{t.cols.status}</th>
          <th scope="col" className={th}>{t.cols.email}</th>
          <th scope="col" className={th}>{t.cols.badge}</th>
          <th scope="col" className={cn(th, "text-right")}>{t.cols.sparks}</th>
          <th scope="col" className={th}>{t.cols.lastLogin}</th>
          <th scope="col" className={th}>{t.cols.created}</th>
        </>
      }
    >
      {items.map((u) => {
        const { primary, secondary } = userLines(u, c.deletedAccount);
        const href = userHref(u.id);
        return (
          <tr
            key={u.id}
            onClick={(e) => {
              if ((e.target as HTMLElement).closest("a,button")) return;
              router.push(href);
            }}
            className="cursor-pointer transition-colors hover:bg-surface-2"
          >
            <td className={cn(td, "max-w-[18rem]")}>
              <Link href={href} className="font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]">
                {primary}
              </Link>
              {secondary && <span className="block truncate text-xs text-muted">{secondary}</span>}
            </td>
            <td className={td}>
              <RoleChip role={u.role} />
            </td>
            <td className={td}>
              <AccountStatusChip status={u.status} deleted={Boolean(u.deleted_at)} />
            </td>
            <td className={td}>
              {u.email && !u.deleted_at ? <EmailChip verified={Boolean(u.email_verified_at)} /> : <span className="text-muted">{c.dash}</span>}
            </td>
            <td className={td}>{u.role === "brand" ? <BadgeChip verified={u.verified_brand} /> : <span className="text-muted">{c.dash}</span>}</td>
            <td className={cn(td, "text-right font-mono tabular-nums")}>
              {u.role !== "brand" || u.sparks === null ? <span className="text-muted">{c.dash}</span> : formatCount(u.sparks)}
            </td>
            <td className={td}>
              <When iso={u.last_login_at} />
            </td>
            <td className={cn(td, "whitespace-nowrap font-mono")}>{formatKarachiDate(u.created_at)}</td>
          </tr>
        );
      })}
    </AdminTable>
  );
}
