"use client";

import { BadgeCheck, BadgeX, Ban, Eye, EyeOff, Mail, MailX, RotateCcw, Send, Trash2 } from "lucide-react";
import { useState } from "react";
import { usePrefs } from "@/components/providers";
import { TextAreaField, TextField } from "@/components/ui/field";
import { AdminDialog } from "@/features/admin/dialog";
import { adminProblem, textError } from "@/features/admin/user-actions";
import { fmt } from "@/i18n/format";
import { ApiError } from "@/lib/api/client";
import { fieldErrors, hasCode } from "@/lib/api/problem";
import type { PlatformMessageKind, PlatformPersonDetail } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import {
  useOwnerBadge,
  useOwnerDelete,
  useOwnerSuspend,
  useOwnerUnsuspend,
  useSendOwnerMessage,
} from "./api";

/** Limits from `domain::moderation` and `domain::owner`. */
const LIMITS = { reasonMin: 3, reasonMax: 500, subjectMin: 3, subjectMax: 120, bodyMin: 10, bodyMax: 5000 } as const;

type Target = { id: string; name: string };
type DialogProps = { user: Target; onClose: () => void; onDone: (message: string) => void };

/** A reason (3 to 500) plus the typed confirmation word; returns the field errors, empty when fine. */
function checkReasonAndWord(
  reason: string,
  word: string,
  expected: string,
  t: { tooShort: string; tooLong: string; confirmWordWrong: string },
): { reason?: string; word?: string } {
  const next: { reason?: string; word?: string } = {};
  const r = textError(reason, LIMITS.reasonMin, LIMITS.reasonMax, { short: t.tooShort, long: t.tooLong });
  if (r) next.reason = r;
  if (word.trim().toUpperCase() !== expected) next.word = fmt(t.confirmWordWrong, { word: expected });
  return next;
}

function ReasonFields({
  reason,
  word,
  expected,
  errors,
  serverReason,
  onReason,
  onWord,
}: {
  reason: string;
  word: string;
  expected: string;
  errors: { reason?: string; word?: string };
  serverReason?: string;
  onReason: (value: string) => void;
  onWord: (value: string) => void;
}) {
  const t = usePrefs().t.owner.personDialogs;
  return (
    <>
      <TextField
        label={t.reasonLabel}
        value={reason}
        maxLength={LIMITS.reasonMax + 20}
        onChange={(e) => onReason(e.target.value)}
        placeholder={t.reasonPlaceholder}
        hint={t.reasonHint}
        error={errors.reason ?? serverReason}
        autoComplete="off"
        required
      />
      <TextField
        label={fmt(t.confirmWordLabel, { word: expected })}
        value={word}
        onChange={(e) => onWord(e.target.value)}
        error={errors.word}
        autoComplete="off"
        autoCapitalize="characters"
        spellCheck={false}
        className="[&_input]:font-mono"
        required
      />
    </>
  );
}

/** Suspend: a reason and typing SUSPEND (it signs them out everywhere on their next request). */
export function SuspendDialog({ user, onClose, onDone }: DialogProps) {
  const { t: all } = usePrefs();
  const t = all.owner.personDialogs;
  const mutation = useOwnerSuspend(user.id);
  const [reason, setReason] = useState("");
  const [word, setWord] = useState("");
  const [errors, setErrors] = useState<{ reason?: string; word?: string }>({});

  function submit() {
    const next = checkReasonAndWord(reason, word, t.suspendWord, t);
    setErrors(next);
    if (Object.keys(next).length) return;
    mutation.mutate(reason.trim(), { onSuccess: () => onDone(fmt(t.done.suspend, { name: user.name })) });
  }

  return (
    <AdminDialog
      title={fmt(t.suspendTitle, { name: user.name })}
      body={t.suspendBody}
      tone="danger"
      icon={<Ban className="size-[18px]" aria-hidden />}
      confirmLabel={t.suspendConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all, ["reason"])}
      onClose={onClose}
      onSubmit={submit}
    >
      <ReasonFields
        reason={reason}
        word={word}
        expected={t.suspendWord}
        errors={errors}
        serverReason={fieldErrors(mutation.error).reason}
        onReason={(v) => {
          setReason(v);
          setErrors((p) => ({ ...p, reason: undefined }));
        }}
        onWord={(v) => {
          setWord(v);
          setErrors((p) => ({ ...p, word: undefined }));
        }}
      />
    </AdminDialog>
  );
}

export function UnsuspendDialog({ user, onClose, onDone }: DialogProps) {
  const { t: all } = usePrefs();
  const t = all.owner.personDialogs;
  const mutation = useOwnerUnsuspend(user.id);
  return (
    <AdminDialog
      title={fmt(t.unsuspendTitle, { name: user.name })}
      body={t.unsuspendBody}
      icon={<RotateCcw className="size-[18px]" aria-hidden />}
      confirmLabel={t.unsuspendConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all)}
      onClose={onClose}
      onSubmit={() => mutation.mutate(undefined, { onSuccess: () => onDone(fmt(t.done.unsuspend, { name: user.name })) })}
    />
  );
}

/** Give or remove the brand badge (not the same as a verified email). */
export function BadgeDialog({ user, verified, onClose, onDone }: DialogProps & { verified: boolean }) {
  const { t: all } = usePrefs();
  const t = all.owner.personDialogs;
  const mutation = useOwnerBadge(user.id);
  return (
    <AdminDialog
      title={fmt(verified ? t.verifyTitle : t.unverifyTitle, { name: user.name })}
      body={verified ? t.verifyBody : t.unverifyBody}
      tone={verified ? "primary" : "danger"}
      icon={verified ? <BadgeCheck className="size-[18px]" aria-hidden /> : <BadgeX className="size-[18px]" aria-hidden />}
      confirmLabel={verified ? t.verifyConfirm : t.unverifyConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all)}
      onClose={onClose}
      onSubmit={() =>
        mutation.mutate(verified, {
          onSuccess: () => onDone(fmt(verified ? t.done.verify : t.done.unverify, { name: user.name })),
        })
      }
    />
  );
}

/**
 * Delete: a reason and typing DELETE. Accounts with open deals can't go (the API answers 409
 * `active_deals` with the count): the dialog says so up front, and offers suspension instead.
 */
export function DeleteDialog({
  user,
  openDeals,
  onClose,
  onDone,
  onSuspendInstead,
}: DialogProps & { openDeals: number; onSuspendInstead?: () => void }) {
  const { t: all } = usePrefs();
  const t = all.owner.personDialogs;
  const mutation = useOwnerDelete(user.id);
  const [reason, setReason] = useState("");
  const [word, setWord] = useState("");
  const [errors, setErrors] = useState<{ reason?: string; word?: string }>({});
  const conflict = mutation.error instanceof ApiError && hasCode(mutation.error, "active_deals");
  const blocking = conflict && mutation.error instanceof ApiError ? (mutation.error.problem.active_deals ?? openDeals) : openDeals;

  if (blocking > 0) {
    return (
      <AdminDialog
        title={fmt(t.openDealsTitle, { n: blocking })}
        body={t.openDealsBody}
        icon={<Ban className="size-[18px]" aria-hidden />}
        confirmLabel={onSuspendInstead ? t.suspendInstead : all.admin.dialogs.close}
        pending={false}
        onClose={onClose}
        onSubmit={onSuspendInstead ?? onClose}
      />
    );
  }

  function submit() {
    const next = checkReasonAndWord(reason, word, t.deleteWord, t);
    setErrors(next);
    if (Object.keys(next).length) return;
    mutation.mutate(reason.trim(), { onSuccess: () => onDone(fmt(t.done.delete, { name: user.name })) });
  }

  return (
    <AdminDialog
      title={fmt(t.deleteTitle, { name: user.name })}
      body={t.deleteBody}
      tone="danger"
      icon={<Trash2 className="size-[18px]" aria-hidden />}
      confirmLabel={t.deleteConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all, ["reason"])}
      onClose={onClose}
      onSubmit={submit}
    >
      <ReasonFields
        reason={reason}
        word={word}
        expected={t.deleteWord}
        errors={errors}
        serverReason={fieldErrors(mutation.error).reason}
        onReason={(v) => {
          setReason(v);
          setErrors((p) => ({ ...p, reason: undefined }));
        }}
        onWord={(v) => {
          setWord(v);
          setErrors((p) => ({ ...p, word: undefined }));
        }}
      />
    </AdminDialog>
  );
}

const KINDS: PlatformMessageKind[] = ["info", "warning", "final_warning"];

const KIND_ACTIVE: Record<PlatformMessageKind, string> = {
  info: "border-ink bg-volt text-ink",
  warning: "border-ink bg-chai text-ink",
  final_warning: "border-ink bg-pink text-ink",
};

/**
 * Write to the person: kind, subject and plain text, with a preview of the framed email. Says up front
 * whether it will be emailed (a verified address) or only shown in their notifications; every message
 * is saved either way.
 */
export function MessageDialog({
  person,
  onClose,
  onDone,
}: {
  person: PlatformPersonDetail;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const { t: all } = usePrefs();
  const t = all.owner.personDialogs;
  const name = person.person.display;
  const email = person.actions.message_by_email ? person.person.email : null;
  const mutation = useSendOwnerMessage(person.person.id);
  const [kind, setKind] = useState<PlatformMessageKind>("info");
  const [subject, setSubject] = useState("");
  const [body, setBody] = useState("");
  const [preview, setPreview] = useState(false);
  const [errors, setErrors] = useState<{ subject?: string; body?: string }>({});
  const server = fieldErrors(mutation.error);

  function submit() {
    const next: typeof errors = {};
    const s = textError(subject, LIMITS.subjectMin, LIMITS.subjectMax, { short: t.tooShort, long: t.tooLong });
    if (s) next.subject = s;
    const b = textError(body, LIMITS.bodyMin, LIMITS.bodyMax, { short: t.tooShort, long: t.tooLong });
    if (b) next.body = b;
    setErrors(next);
    if (Object.keys(next).length) return;
    mutation.mutate(
      { kind, subject: subject.trim(), body: body.trim() },
      {
        onSuccess: (sent) =>
          onDone(
            sent.delivered
              ? fmt(t.sentEmail, { email: sent.sent_to_email ?? "" })
              : sent.error && sent.error !== "no verified email"
                ? fmt(t.sentFailed, { error: sent.error })
                : t.sentInApp,
          ),
      },
    );
  }

  const note = t.previewNote[kind] ?? "";
  return (
    <AdminDialog
      title={fmt(t.messageTitle, { name })}
      body={
        <span className="flex items-start gap-2">
          {email ? <Mail className="mt-1 size-4 shrink-0" aria-hidden /> : <MailX className="mt-1 size-4 shrink-0" aria-hidden />}
          <span>
            {email ? fmt(t.willEmail, { email }) : t.inAppOnly} {t.saved}
          </span>
        </span>
      }
      icon={<Send className="size-[18px]" aria-hidden />}
      confirmLabel={t.send}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all, ["subject", "body", "kind"])}
      onClose={onClose}
      onSubmit={submit}
    >
      <fieldset>
        <legend className="mb-1.5 text-sm font-semibold">{t.kindLabel}</legend>
        <div role="radiogroup" aria-label={t.kindLabel} className="flex flex-wrap gap-2">
          {KINDS.map((k) => (
            <button
              key={k}
              type="button"
              role="radio"
              aria-checked={kind === k}
              onClick={() => setKind(k)}
              className={cn(
                "tap-target relative inline-flex h-10 items-center rounded-full border-2 px-4 text-sm font-semibold transition-colors duration-150",
                kind === k ? KIND_ACTIVE[k] : "border-line text-muted hover:text-fg",
              )}
            >
              {all.owner.person.messageKinds[k] ?? k}
            </button>
          ))}
        </div>
        <p className="mt-1.5 text-sm text-muted">{t.kindHelp[kind]}</p>
      </fieldset>
      <TextField
        label={t.subjectLabel}
        value={subject}
        maxLength={LIMITS.subjectMax + 20}
        onChange={(e) => {
          setSubject(e.target.value);
          setErrors((p) => ({ ...p, subject: undefined }));
        }}
        hint={t.subjectHint}
        error={errors.subject ?? server.subject}
        autoComplete="off"
        required
      />
      <TextAreaField
        label={t.bodyLabel}
        value={body}
        rows={7}
        maxLength={LIMITS.bodyMax + 100}
        onChange={(e) => {
          setBody(e.target.value);
          setErrors((p) => ({ ...p, body: undefined }));
        }}
        hint={t.bodyHint}
        counter={`${body.trim().length.toLocaleString("en-PK")} / ${LIMITS.bodyMax.toLocaleString("en-PK")}`}
        error={errors.body ?? server.body}
        required
      />
      <div>
        <button
          type="button"
          onClick={() => setPreview((v) => !v)}
          aria-expanded={preview}
          className="tap-target relative inline-flex min-h-10 items-center gap-2 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
        >
          {preview ? <EyeOff className="size-4" aria-hidden /> : <Eye className="size-4" aria-hidden />}
          {preview ? t.hidePreview : t.preview}
        </button>
        {preview && (
          <div className="mt-2 rounded-2xl bg-surface-2 p-4 text-sm leading-relaxed">
            <p className="font-semibold">{subject.trim() || t.subjectLabel}</p>
            <p className="mt-3">{fmt(t.previewHello, { name })}</p>
            <p className="mt-2 text-muted">
              {t.previewIntro} {note}
            </p>
            <p className="mt-2 text-xs text-muted">{t.previewUrdu}</p>
            <p className="mt-3 whitespace-pre-line rounded-xl border-2 border-line bg-surface p-3 [overflow-wrap:anywhere]">
              {body.trim() || t.bodyLabel}
            </p>
          </div>
        )}
      </div>
    </AdminDialog>
  );
}
