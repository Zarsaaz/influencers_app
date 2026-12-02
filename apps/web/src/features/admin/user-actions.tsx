"use client";

import { Ban, BadgeCheck, BadgeX, Coins, RotateCcw } from "lucide-react";
import { useState } from "react";
import { usePrefs } from "@/components/providers";
import { TextField } from "@/components/ui/field";
import { fmt } from "@/i18n/format";
import type { AppCopy } from "@/i18n/app";
import { fieldErrors, hasCode, problemMessage } from "@/lib/api/problem";
import { formatCount, formatSigned } from "@/lib/numbers";
import { useAdjustSparks, useBrandBadge, useSuspendUser, useUnsuspendUser } from "./api";
import { AdminDialog, DialogFact } from "./dialog";

/** Limits from `domain::moderation`. */
export const LIMITS = {
  reasonMin: 3,
  reasonMax: 500,
  noteMin: 3,
  noteMax: 1000,
  sparksNoteMin: 3,
  sparksNoteMax: 200,
  sparksMax: 1000,
} as const;

/**
 * Form-level text for a failed admin action: a 409 `invalid_state` means someone else changed it
 * first (the data refetches on its own); field problems listed in `inline` show next to their field.
 */
export function adminProblem(error: unknown, all: AppCopy, inline: readonly string[] = []): string | null {
  if (!error) return null;
  if (hasCode(error, "invalid_state")) return all.admin.common.invalidState;
  const fields = fieldErrors(error);
  const keys = Object.keys(fields);
  if (keys.length && keys.every((k) => inline.includes(k))) return null;
  if (keys.length) return keys.map((k) => fields[k]).join(" ");
  return problemMessage(error, all);
}

/** Checks a free-text field against `min`-`max` characters (after trimming). */
export function textError(value: string, min: number, max: number, t: { short: string; long: string }): string | null {
  const n = value.trim().length;
  if (n < min) return fmt(t.short, { min });
  if (n > max) return fmt(t.long, { max: max.toLocaleString("en-PK") });
  return null;
}

type Target = { id: string; name: string };

/** Suspend: a reason (3 to 500) and typing SUSPEND, because it signs the account out everywhere at once. */
export function SuspendDialog({ user, onClose, onDone }: { user: Target; onClose: () => void; onDone: (message: string) => void }) {
  const { t: all } = usePrefs();
  const t = all.admin.dialogs;
  const mutation = useSuspendUser(user.id);
  const [reason, setReason] = useState("");
  const [word, setWord] = useState("");
  const [errors, setErrors] = useState<{ reason?: string; word?: string }>({});
  const server = fieldErrors(mutation.error);

  function submit() {
    const next: typeof errors = {};
    const r = textError(reason, LIMITS.reasonMin, LIMITS.reasonMax, { short: t.reasonShort, long: t.reasonLong });
    if (r) next.reason = r;
    if (word.trim().toUpperCase() !== t.confirmWord) next.word = fmt(t.confirmWordWrong, { word: t.confirmWord });
    setErrors(next);
    if (Object.keys(next).length) return;
    mutation.mutate(reason.trim(), { onSuccess: () => onDone(fmt(all.admin.user.done.suspend ?? "", { name: user.name })) });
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
      <TextField
        label={t.reasonLabel}
        value={reason}
        maxLength={LIMITS.reasonMax + 20}
        onChange={(e) => {
          setReason(e.target.value);
          setErrors((p) => ({ ...p, reason: undefined }));
        }}
        placeholder={t.reasonPlaceholder}
        hint={t.reasonHint}
        error={errors.reason ?? server.reason}
        autoComplete="off"
        required
      />
      <TextField
        label={fmt(t.confirmWordLabel, { word: t.confirmWord })}
        value={word}
        onChange={(e) => {
          setWord(e.target.value);
          setErrors((p) => ({ ...p, word: undefined }));
        }}
        error={errors.word}
        autoComplete="off"
        autoCapitalize="characters"
        spellCheck={false}
        className="[&_input]:font-mono"
        required
      />
    </AdminDialog>
  );
}

export function UnsuspendDialog({ user, onClose, onDone }: { user: Target; onClose: () => void; onDone: (message: string) => void }) {
  const { t: all } = usePrefs();
  const t = all.admin.dialogs;
  const mutation = useUnsuspendUser(user.id);
  return (
    <AdminDialog
      title={fmt(t.unsuspendTitle, { name: user.name })}
      body={t.unsuspendBody}
      icon={<RotateCcw className="size-[18px]" aria-hidden />}
      confirmLabel={t.unsuspendConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all)}
      onClose={onClose}
      onSubmit={() => mutation.mutate(undefined, { onSuccess: () => onDone(fmt(all.admin.user.done.unsuspend ?? "", { name: user.name })) })}
    />
  );
}

/** Give (`verify`) or take away the verified badge. Removing it is the destructive one. */
export function BadgeDialog({
  brand,
  verify,
  onClose,
  onDone,
}: {
  brand: Target;
  verify: boolean;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const { t: all } = usePrefs();
  const t = all.admin.dialogs;
  const mutation = useBrandBadge();
  return (
    <AdminDialog
      title={fmt(verify ? t.verifyTitle : t.unverifyTitle, { name: brand.name })}
      body={verify ? t.verifyBody : t.unverifyBody}
      tone={verify ? "primary" : "danger"}
      icon={verify ? <BadgeCheck className="size-[18px]" aria-hidden /> : <BadgeX className="size-[18px]" aria-hidden />}
      confirmLabel={verify ? t.verifyConfirm : t.unverifyConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all)}
      onClose={onClose}
      onSubmit={() =>
        mutation.mutate(
          { id: brand.id, verified: verify },
          { onSuccess: () => onDone(fmt((verify ? all.admin.user.done.verify : all.admin.user.done.unverify) ?? "", { name: brand.name })) },
        )
      }
    />
  );
}

/** A signed whole number in -1000..1000 except 0, or null. */
function parseDelta(raw: string): number | null {
  const cleaned = raw.trim().replace(/^\+/, "").replace(/[−–]/g, "-");
  if (!/^-?\d{1,4}$/.test(cleaned)) return null;
  const n = Number(cleaned);
  return n !== 0 && Math.abs(n) <= LIMITS.sparksMax ? n : null;
}

/**
 * Adjust a brand's Sparks: a signed change and a note the brand sees. Previews the new balance and
 * refuses to go below zero before asking the API (which answers 409 `insufficient_sparks` anyway).
 * Ends on the balance the API reports.
 */
export function SparksDialog({
  user,
  balance,
  onClose,
  onDone,
}: {
  user: Target;
  balance: number;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const { t: all } = usePrefs();
  const t = all.admin.dialogs;
  const mutation = useAdjustSparks(user.id);
  const [delta, setDelta] = useState("");
  const [note, setNote] = useState("");
  const [errors, setErrors] = useState<{ delta?: string; note?: string }>({});
  const [result, setResult] = useState<number | null>(null);
  const parsed = parseDelta(delta);
  const server = fieldErrors(mutation.error);
  const after = parsed === null ? null : balance + parsed;

  function submit() {
    const next: typeof errors = {};
    if (parsed === null) next.delta = t.deltaInvalid;
    else if (balance + parsed < 0) next.delta = t.belowZero;
    const n = textError(note, LIMITS.sparksNoteMin, LIMITS.sparksNoteMax, { short: all.admin.common.noteShort, long: all.admin.common.noteLong });
    if (n) next.note = n;
    setErrors(next);
    if (parsed === null || Object.keys(next).length) return;
    mutation.mutate(
      { delta: parsed, note: note.trim() },
      { onSuccess: (res) => setResult(res.sparks) },
    );
  }

  // After a save the dialog shows the new balance; closing it then reports back to the page.
  function close() {
    if (result === null) onClose();
    else onDone(fmt(all.admin.user.done.adjust ?? "", { name: user.name, n: formatCount(result) }));
  }

  const below = hasCode(mutation.error, "insufficient_sparks");
  return (
    <AdminDialog
      title={fmt(t.adjustTitle, { name: user.name })}
      body={t.adjustBody}
      icon={<Coins className="size-[18px]" aria-hidden />}
      confirmLabel={t.adjustConfirm}
      pending={mutation.isPending}
      error={below ? t.belowZero : adminProblem(mutation.error, all, ["delta", "note"])}
      done={result === null ? null : fmt(t.adjusted, { n: formatCount(result) })}
      onClose={close}
      onSubmit={submit}
    >
      <TextField
        label={t.deltaLabel}
        value={delta}
        inputMode="numeric"
        autoComplete="off"
        onChange={(e) => {
          setDelta(e.target.value);
          setErrors((p) => ({ ...p, delta: undefined }));
        }}
        placeholder={t.deltaPlaceholder}
        hint={t.deltaHint}
        error={errors.delta ?? server.delta}
        className="max-w-xs [&_input]:font-mono"
        required
      />
      <DialogFact label={all.admin.user.sparks}>
        <span className="font-mono tabular-nums">
          {after === null
            ? formatCount(balance)
            : fmt(t.balancePreview, { from: formatCount(balance), to: formatCount(after) })}
        </span>
        {parsed !== null && (
          <span className={after !== null && after < 0 ? "ml-2 font-mono text-danger" : "ml-2 font-mono text-muted"}>
            ({formatSigned(parsed)})
          </span>
        )}
      </DialogFact>
      <TextField
        label={t.sparksNoteLabel}
        value={note}
        maxLength={LIMITS.sparksNoteMax + 20}
        onChange={(e) => {
          setNote(e.target.value);
          setErrors((p) => ({ ...p, note: undefined }));
        }}
        placeholder={t.sparksNotePlaceholder}
        hint={t.sparksNoteHint}
        error={errors.note ?? server.note}
        autoComplete="off"
        required
      />
    </AdminDialog>
  );
}
