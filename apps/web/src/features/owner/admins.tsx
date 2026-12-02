"use client";

import { Check, CircleCheck, Copy, KeyRound, ShieldCheck, Trash2, UserPlus } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { TextField } from "@/components/ui/field";
import { useModalDialog } from "@/components/ui/use-modal-dialog";
import { AdminDialog } from "@/features/admin/dialog";
import { AccountStatusChip, AdminTable, td, th, useToast, When } from "@/features/admin/parts";
import { adminProblem } from "@/features/admin/user-actions";
import { fmt } from "@/i18n/format";
import { fieldErrors, hasCode } from "@/lib/api/problem";
import type { PlatformAdmin } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { useAdmins, useCreateAdmin, useRemoveAdmin, useResetAdminPassword } from "./api";
import { LoadFailed, SectionHeader } from "./parts";

/** 20 random characters from an unambiguous alphabet, in groups of five: about 115 bits. */
export function strongPassword(): string {
  const alphabet = "abcdefghjkmnpqrstuvwxyzABCDEFGHJKMNPQRSTUVWXYZ23456789";
  const bytes = new Uint32Array(20);
  crypto.getRandomValues(bytes);
  const chars = Array.from(bytes, (b) => alphabet[b % alphabet.length]);
  return [0, 5, 10, 15].map((i) => chars.slice(i, i + 5).join("")).join("-");
}

/** A hint only: the API is the judge (it also refuses common passwords). */
function strength(password: string): "short" | "ok" | "strong" {
  if (password.length < 10) return "short";
  const classes = [/[a-z]/, /[A-Z]/, /\d/, /[^A-Za-z0-9]/].filter((r) => r.test(password)).length;
  return password.length >= 16 && classes >= 3 ? "strong" : "ok";
}

/**
 * /owner/admins: the moderation admins. Create one (email + password, or a generated password shown
 * once), give one a new password, or remove one (signed out at once, never back). The list refreshes
 * at most once a minute while the tab is visible.
 */
export function OwnerAdmins() {
  const { t: all } = usePrefs();
  const t = all.owner.admins;
  const query = useAdmins();
  const toast = useToast();
  const [dialog, setDialog] = useState<{ kind: "create" } | { kind: "reset" | "remove"; admin: PlatformAdmin } | null>(null);

  return (
    <>
      <SectionHeader
        title={t.title}
        sub={t.sub}
        actions={
          <button type="button" onClick={() => setDialog({ kind: "create" })} className={buttonClasses("volt", "md")}>
            <UserPlus className="size-[18px]" aria-hidden /> {t.create}
          </button>
        }
      />
      <section className="box min-w-0 rounded-3xl p-5 md:p-6">
        {query.isPending ? (
          <ul className="divide-y divide-line" aria-hidden>
            {Array.from({ length: 3 }, (_, i) => (
              <li key={i} className="flex items-center gap-4 py-3.5 motion-safe:animate-pulse">
                <span className="h-3.5 flex-1 rounded-full bg-surface-2" />
                <span className="h-3.5 w-24 rounded-full bg-surface-2" />
              </li>
            ))}
          </ul>
        ) : query.isError || !query.data ? (
          <LoadFailed onRetry={() => query.refetch()} />
        ) : query.data.items.length === 0 ? (
          <EmptyState
            icon={<ShieldCheck />}
            title={t.none}
            body={t.noneBody}
            action={
              <button type="button" onClick={() => setDialog({ kind: "create" })} className={buttonClasses("volt", "sm")}>
                <UserPlus className="size-4" aria-hidden /> {t.create}
              </button>
            }
          />
        ) : (
          <AdminTable
            caption={t.caption}
            minWidth="min-w-[44rem]"
            head={
              <>
                <th scope="col" className={th}>{t.cols.email}</th>
                <th scope="col" className={th}>{t.cols.status}</th>
                <th scope="col" className={th}>{t.cols.created}</th>
                <th scope="col" className={th}>{t.cols.lastLogin}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.actions}</th>
              </>
            }
          >
            {query.data.items.map((a) => (
              <tr key={a.id}>
                <td className={cn(td, "whitespace-nowrap font-semibold")}>{a.email}</td>
                <td className={td}>
                  <AccountStatusChip status={a.status} />
                </td>
                <td className={cn(td, "text-xs")}>
                  <When iso={a.created_at} />
                </td>
                <td className={cn(td, "text-xs")}>
                  {a.last_login_at ? <When iso={a.last_login_at} /> : <span className="text-muted">{t.never}</span>}
                </td>
                <td className={cn(td, "text-right")}>
                  <div className="flex justify-end gap-2">
                    <button
                      type="button"
                      onClick={() => setDialog({ kind: "reset", admin: a })}
                      className={buttonClasses("outline", "sm")}
                      aria-label={`${t.resetPassword}: ${a.email}`}
                    >
                      <KeyRound className="size-4" aria-hidden /> {t.resetPassword}
                    </button>
                    <button
                      type="button"
                      onClick={() => setDialog({ kind: "remove", admin: a })}
                      className={buttonClasses("ghost", "sm", "text-danger")}
                      aria-label={`${t.remove}: ${a.email}`}
                    >
                      <Trash2 className="size-4" aria-hidden /> {t.remove}
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </AdminTable>
        )}
      </section>

      {dialog?.kind === "create" && <CreateAdminDialog onClose={() => setDialog(null)} />}
      {dialog?.kind === "reset" && <ResetPasswordDialog admin={dialog.admin} onClose={() => setDialog(null)} />}
      {dialog?.kind === "remove" && (
        <RemoveAdminDialog
          admin={dialog.admin}
          onClose={() => setDialog(null)}
          onDone={(message) => {
            setDialog(null);
            toast.show(message);
          }}
        />
      )}
      {toast.node}
    </>
  );
}

/** Password field with a "Generate" button and a strength hint. */
function PasswordField({
  value,
  onChange,
  error,
}: {
  value: string;
  onChange: (value: string) => void;
  error?: string;
}) {
  const t = usePrefs().t.owner.admins;
  const level = strength(value);
  return (
    <div>
      <TextField
        label={t.passwordLabel}
        type="password"
        revealable
        value={value}
        maxLength={128}
        onChange={(e) => onChange(e.target.value)}
        hint={t.passwordHint}
        error={error}
        autoComplete="new-password"
        spellCheck={false}
        className="[&_input]:font-mono"
        required
      />
      <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
        <p className={cn("text-sm", level === "short" ? "text-muted" : level === "strong" ? "font-semibold" : "")} aria-live="polite">
          {value ? fmt(t.strengthLabel, { level: t.strength[level] ?? level }) : ""}
        </p>
        <button type="button" onClick={() => onChange(strongPassword())} className={buttonClasses("outline", "sm")} title={t.generateLabel}>
          <KeyRound className="size-4" aria-hidden /> {t.generate}
        </button>
      </div>
    </div>
  );
}

/** The password, shown once, with a copy button. */
function OneTimeSecret({ email, password }: { email: string; password: string }) {
  const t = usePrefs().t.owner.admins;
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 2000);
    return () => window.clearTimeout(timer);
  }, [copied]);
  return (
    <div className="rounded-2xl bg-surface-2 p-4 text-sm">
      <p className="text-muted">{t.emailLabel}</p>
      <p className="font-semibold [overflow-wrap:anywhere]">{email}</p>
      <p className="mt-3 text-muted">{t.passwordLabel}</p>
      <div className="mt-1 flex flex-wrap items-center gap-3">
        <code className="min-w-0 select-all font-mono text-base font-semibold [overflow-wrap:anywhere]">{password}</code>
        <button
          type="button"
          onClick={() => {
            void navigator.clipboard?.writeText(password).then(() => setCopied(true), () => {});
          }}
          className={buttonClasses("outline", "sm")}
        >
          {copied ? <Check className="size-4" aria-hidden /> : <Copy className="size-4" aria-hidden />}
          {copied ? t.copied : t.copyPassword}
        </button>
      </div>
      <p className="sr-only" role="status">
        {copied ? t.copied : ""}
      </p>
    </div>
  );
}

/** After a create or a reset: the credentials once, then Done. A native modal like the other dialogs. */
function CredentialsDialog({
  title,
  body,
  email,
  password,
  onClose,
}: {
  title: string;
  body: string;
  email: string;
  password: string;
  onClose: () => void;
}) {
  const t = usePrefs().t.owner.admins;
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  useModalDialog(ref, true, onClose);
  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      className="m-auto max-h-[calc(100dvh-2rem)] w-[min(32rem,calc(100vw-2rem))] max-w-none overflow-y-auto rounded-3xl border-2 border-ink bg-surface p-0 text-fg shadow-[6px_6px_0_0_var(--pop-shadow)] backdrop:bg-ink/75"
    >
      <div className="p-6 md:p-7" role="status">
        <span className="grid size-12 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
          <CircleCheck className="size-6" />
        </span>
        <h2 id={titleId} className="mt-4 font-display text-xl font-extrabold leading-tight tracking-[-0.03em]">
          {title}
        </h2>
        <p className="mt-2 leading-relaxed text-muted">{body}</p>
        <div className="mt-5">
          <OneTimeSecret email={email} password={password} />
        </div>
        <div className="mt-6 flex justify-end">
          <button type="button" onClick={onClose} className={buttonClasses("volt", "md")}>
            {t.doneButton}
          </button>
        </div>
      </div>
    </dialog>
  );
}

function CreateAdminDialog({ onClose }: { onClose: () => void }) {
  const { t: all } = usePrefs();
  const t = all.owner.admins;
  const mutation = useCreateAdmin();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [created, setCreated] = useState<{ email: string; password: string } | null>(null);
  const server = fieldErrors(mutation.error);

  if (created) {
    return <CredentialsDialog title={t.createdTitle} body={t.createdBody} email={created.email} password={created.password} onClose={onClose} />;
  }
  const conflict = hasCode(mutation.error, "already_admin")
    ? t.alreadyAdmin
    : hasCode(mutation.error, "email_taken")
      ? t.emailTaken
      : null;
  return (
    <AdminDialog
      title={t.createTitle}
      body={t.createBody}
      icon={<UserPlus className="size-[18px]" aria-hidden />}
      confirmLabel={t.createConfirm}
      pending={mutation.isPending}
      error={conflict ?? adminProblem(mutation.error, all, ["email", "password"])}
      onClose={onClose}
      onSubmit={() =>
        mutation.mutate(
          { email: email.trim(), password },
          { onSuccess: (admin) => setCreated({ email: admin.email, password }) },
        )
      }
    >
      <TextField
        label={t.emailLabel}
        type="email"
        value={email}
        onChange={(e) => setEmail(e.target.value)}
        error={server.email}
        autoComplete="off"
        spellCheck={false}
        maxLength={254}
        required
      />
      <PasswordField value={password} onChange={setPassword} error={server.password} />
    </AdminDialog>
  );
}

function ResetPasswordDialog({ admin, onClose }: { admin: PlatformAdmin; onClose: () => void }) {
  const { t: all } = usePrefs();
  const t = all.owner.admins;
  const mutation = useResetAdminPassword();
  const [password, setPassword] = useState("");
  const [done, setDone] = useState(false);
  if (done) {
    return <CredentialsDialog title={t.resetDoneTitle} body={t.createdBody} email={admin.email} password={password} onClose={onClose} />;
  }
  return (
    <AdminDialog
      title={fmt(t.resetTitle, { email: admin.email })}
      body={t.resetBody}
      icon={<KeyRound className="size-[18px]" aria-hidden />}
      confirmLabel={t.resetConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all, ["password"])}
      onClose={onClose}
      onSubmit={() => mutation.mutate({ id: admin.id, password }, { onSuccess: () => setDone(true) })}
    >
      <PasswordField value={password} onChange={setPassword} error={fieldErrors(mutation.error).password} />
    </AdminDialog>
  );
}

function RemoveAdminDialog({
  admin,
  onClose,
  onDone,
}: {
  admin: PlatformAdmin;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const { t: all } = usePrefs();
  const t = all.owner.admins;
  const d = all.owner.personDialogs;
  const mutation = useRemoveAdmin();
  const [word, setWord] = useState("");
  const [error, setError] = useState<string | undefined>();
  return (
    <AdminDialog
      title={fmt(t.removeTitle, { email: admin.email })}
      body={t.removeBody}
      tone="danger"
      icon={<Trash2 className="size-[18px]" aria-hidden />}
      confirmLabel={t.removeConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all)}
      onClose={onClose}
      onSubmit={() => {
        if (word.trim().toUpperCase() !== d.deleteWord) {
          setError(fmt(d.confirmWordWrong, { word: d.deleteWord }));
          return;
        }
        mutation.mutate(admin.id, { onSuccess: () => onDone(fmt(t.removed, { email: admin.email })) });
      }}
    >
      <TextField
        label={fmt(d.confirmWordLabel, { word: d.deleteWord })}
        value={word}
        onChange={(e) => {
          setWord(e.target.value);
          setError(undefined);
        }}
        error={error}
        autoComplete="off"
        autoCapitalize="characters"
        spellCheck={false}
        className="[&_input]:font-mono"
        required
      />
    </AdminDialog>
  );
}
