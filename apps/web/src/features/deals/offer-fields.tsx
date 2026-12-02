"use client";

import { Minus, Plus, Trash2 } from "lucide-react";
import { useId, useMemo, useState, type ReactNode } from "react";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { SelectField, TextField } from "@/components/ui/field";
import { keyLabel, optionLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import type { Compensation, Deliverable, DeliverableKind, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";

/**
 * Form pieces an offer and a campaign share (SPEC §3 deliverables, §4 compensation): the
 * deliverables builder and the compensation picker. The offer composer and the campaign form both
 * use them, so a brand learns one way to describe the work.
 */

/** Deliverable limits (SPEC §3, `domain::offer`). */
export const DELIVERABLE_LIMITS = { notes: 200, rows: 10, count: 10 } as const;

export const COMPENSATIONS: Compensation[] = ["paid", "barter", "paid_plus_product"];
export const KINDS: DeliverableKind[] = ["reel", "story", "post", "carousel"];

export function isKind(value: string): value is DeliverableKind {
  return (KINDS as string[]).includes(value);
}

/** One row of the builder while it is being edited (`uid` keeps React keys stable). */
export type DeliverableDraft = { uid: number; kind: string; count: number; notes: string };

/** Deliverable kinds from `/options` in the reader's language (the four API kinds until it loads). */
export function useKindOptions(options: Options | undefined): { value: string; label: string }[] {
  const { lang } = usePrefs();
  return useMemo(() => {
    const items = options?.deliverable_kinds;
    return items?.length
      ? items.map((k) => ({ value: k.key, label: optionLabel(k, lang) }))
      : KINDS.map((k) => ({ value: k, label: keyLabel(k, undefined, lang) ?? k }));
  }, [options, lang]);
}

/** Builder rows with stable ids; `initial` runs once. */
export function useDeliverableDrafts(initial: () => Omit<DeliverableDraft, "uid">[]) {
  const [rows, setRows] = useState<DeliverableDraft[]>(() => initial().map((r, i) => ({ ...r, uid: i + 1 })));
  return {
    rows,
    update(index: number, patch: Partial<DeliverableDraft>) {
      setRows((prev) => prev.map((r, i) => (i === index ? { ...r, ...patch } : r)));
    },
    add(kind: string) {
      setRows((prev) =>
        prev.length >= DELIVERABLE_LIMITS.rows
          ? prev
          : // A fresh id above every current one, so React keys stay unique.
            [...prev, { uid: Math.max(0, ...prev.map((r) => r.uid)) + 1, kind, count: 1, notes: "" }],
      );
    },
    remove(index: number) {
      setRows((prev) => (prev.length <= 1 ? prev : prev.filter((_, i) => i !== index)));
    },
  };
}

/** Drafts from stored deliverables (a campaign being edited, or one an offer is made from). */
export function draftsFrom(items: Pick<Deliverable, "kind" | "count" | "notes">[]): Omit<DeliverableDraft, "uid">[] {
  return items.map((d) => ({ kind: d.kind, count: d.count, notes: d.notes ?? "" }));
}

/** Request form of the rows (unknown kinds are dropped; validation reports them first). */
export function deliverablesBody(rows: DeliverableDraft[]): { kind: DeliverableKind; count: number; notes: string | null }[] {
  return rows.flatMap((r) => (isKind(r.kind) ? [{ kind: r.kind, count: r.count, notes: r.notes.trim() || null }] : []));
}

/** Row errors under the API's field names (`deliverables[0].count`), mirroring its checks. */
export function validateDeliverables(
  rows: DeliverableDraft[],
  copy: { kind: string; count: string; notes: string },
): Record<string, string> {
  const e: Record<string, string> = {};
  rows.forEach((r, i) => {
    if (!isKind(r.kind)) e[`deliverables[${i}].kind`] = copy.kind;
    if (!Number.isInteger(r.count) || r.count < 1 || r.count > DELIVERABLE_LIMITS.count) e[`deliverables[${i}].count`] = copy.count;
    if (r.notes.trim().length > DELIVERABLE_LIMITS.notes) {
      e[`deliverables[${i}].notes`] = fmt(copy.notes, { max: DELIVERABLE_LIMITS.notes });
    }
  });
  return e;
}

/** The deliverables builder as a panel: one row per kind, a stepper for the count, optional notes. */
export function DeliverablesPanel({
  title,
  sub,
  maxRowsText,
  rows,
  kinds,
  errors,
  onUpdate,
  onAdd,
  onRemove,
}: {
  title: string;
  sub: string;
  maxRowsText: string;
  rows: DeliverableDraft[];
  kinds: { value: string; label: string }[];
  errors: Record<string, string>;
  onUpdate: (index: number, patch: Partial<DeliverableDraft>) => void;
  onAdd: () => void;
  onRemove: (index: number) => void;
}) {
  const t = usePrefs().t.offer;
  const deliverablesErrId = useId();
  const full = rows.length >= DELIVERABLE_LIMITS.rows;
  return (
    <Panel>
      <h2 className="font-display text-lg font-bold tracking-tight">{title}</h2>
      <p className="mt-1 text-sm text-muted">{sub}</p>
      <ol className="mt-4 space-y-3" aria-describedby={errors.deliverables ? deliverablesErrId : undefined}>
        {rows.map((row, i) => (
          <DeliverableRow
            key={row.uid}
            index={i}
            row={row}
            kinds={kinds}
            errors={errors}
            canRemove={rows.length > 1}
            onChange={(patch) => onUpdate(i, patch)}
            onRemove={() => onRemove(i)}
          />
        ))}
      </ol>
      {errors.deliverables && (
        <p id={deliverablesErrId} className="mt-2 text-sm font-medium text-danger">
          {errors.deliverables}
        </p>
      )}
      <div className="mt-4 flex flex-wrap items-center gap-3">
        <button type="button" onClick={onAdd} disabled={full} className={buttonClasses("outline", "sm")}>
          <Plus className="size-4" aria-hidden /> {t.add}
        </button>
        {full && <p className="text-sm text-muted">{maxRowsText}</p>}
      </div>
    </Panel>
  );
}

function DeliverableRow({
  index,
  row,
  kinds,
  errors,
  canRemove,
  onChange,
  onRemove,
}: {
  index: number;
  row: DeliverableDraft;
  kinds: { value: string; label: string }[];
  errors: Record<string, string>;
  canRemove: boolean;
  onChange: (patch: Partial<DeliverableDraft>) => void;
  onRemove: () => void;
}) {
  const t = usePrefs().t.offer;
  const n = index + 1;
  const err = (field: string) => errors[`deliverables[${index}].${field}`];
  const countErr = err("count");

  return (
    <li className="@container rounded-2xl border-2 border-line p-3 md:p-4">
      <fieldset>
        <legend className="sr-only">{fmt(t.rowLabel, { n })}</legend>
        <div className="grid gap-3 @lg:grid-cols-[minmax(0,10rem)_auto_minmax(0,1fr)_auto] @lg:items-start">
          <div className="flex items-end gap-3 @lg:contents">
            <SelectField
              label={t.kind}
              options={kinds}
              value={row.kind}
              onChange={(e) => onChange({ kind: e.target.value })}
              error={err("kind")}
              className="min-w-0 flex-1"
            />
            <div className="shrink-0">
              <span className="mb-1.5 block text-sm font-semibold" id={`count-${row.uid}`}>
                {t.howMany}
              </span>
              <div
                role="group"
                aria-labelledby={`count-${row.uid}`}
                aria-describedby={countErr ? `count-err-${row.uid}` : undefined}
                className={cn("flex h-12 items-center rounded-2xl border-2 bg-bg", countErr ? "border-danger" : "border-line")}
              >
                <button
                  type="button"
                  onClick={() => onChange({ count: Math.max(1, row.count - 1) })}
                  disabled={row.count <= 1}
                  aria-label={t.fewer}
                  className="grid size-11 place-items-center rounded-l-2xl text-fg transition-colors hover:bg-surface-2 disabled:text-muted disabled:opacity-50"
                >
                  <Minus className="size-4" aria-hidden />
                </button>
                <output aria-live="polite" className="w-8 text-center font-mono text-base font-semibold tabular-nums">
                  {row.count}
                </output>
                <button
                  type="button"
                  onClick={() => onChange({ count: Math.min(DELIVERABLE_LIMITS.count, row.count + 1) })}
                  disabled={row.count >= DELIVERABLE_LIMITS.count}
                  aria-label={t.more}
                  className="grid size-11 place-items-center rounded-r-2xl text-fg transition-colors hover:bg-surface-2 disabled:text-muted disabled:opacity-50"
                >
                  <Plus className="size-4" aria-hidden />
                </button>
              </div>
            </div>
            {canRemove && (
              <button
                type="button"
                onClick={onRemove}
                aria-label={fmt(t.remove, { n })}
                className="grid size-12 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg @lg:hidden"
              >
                <Trash2 className="size-[18px]" aria-hidden />
              </button>
            )}
          </div>
          <TextField
            label={t.notes}
            placeholder={t.notesPlaceholder}
            value={row.notes}
            maxLength={DELIVERABLE_LIMITS.notes + 20}
            onChange={(e) => onChange({ notes: e.target.value })}
            error={err("notes")}
            className="min-w-0"
          />
          {canRemove && (
            <button
              type="button"
              onClick={onRemove}
              aria-label={fmt(t.remove, { n })}
              className="mt-7 hidden size-12 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg @lg:grid"
            >
              <Trash2 className="size-[18px]" aria-hidden />
            </button>
          )}
        </div>
        {countErr && (
          <p id={`count-err-${row.uid}`} className="mt-1.5 text-sm font-medium text-danger">
            {countErr}
          </p>
        )}
      </fieldset>
    </li>
  );
}

/** Paid / Barter / Paid + product as three radio cards. `disabled` greys one out (a paid-only creator). */
export function CompensationField({
  value,
  onChange,
  error,
  disabled,
  describedBy,
  note,
}: {
  value: Compensation;
  onChange: (value: Compensation) => void;
  error?: string;
  disabled?: (value: Compensation) => boolean;
  /** Id of the note explaining a disabled choice. */
  describedBy?: string;
  /** Shown under the cards (why one is disabled). */
  note?: ReactNode;
}) {
  const t = usePrefs().t.offer;
  const errId = useId();
  return (
    <fieldset
      role="radiogroup"
      aria-labelledby={`${errId}-legend`}
      aria-describedby={error ? errId : undefined}
      aria-invalid={error ? true : undefined}
      className="@container"
    >
      <legend id={`${errId}-legend`} className="mb-1.5 text-sm font-semibold">
        {t.compensationLabel}
      </legend>
      <div className="grid gap-2 @md:grid-cols-3">
        {COMPENSATIONS.map((c) => {
          const off = disabled?.(c) ?? false;
          const copy = t.compensation[c] ?? { label: c, hint: "" };
          return (
            <label
              key={c}
              className={cn(
                "group flex min-h-16 cursor-pointer flex-col justify-center rounded-2xl border-2 border-line bg-bg px-4 py-2.5 transition-colors duration-150",
                "hover:border-fg has-[:checked]:border-ink has-[:checked]:bg-volt has-[:checked]:text-ink",
                "has-[:focus-visible]:shadow-[3px_3px_0_0_var(--focus)]",
                off && "cursor-not-allowed border-dashed bg-surface-2 text-muted hover:border-line",
                error && "border-danger",
              )}
            >
              <input
                type="radio"
                name="compensation"
                value={c}
                checked={value === c}
                disabled={off}
                aria-describedby={off ? describedBy : undefined}
                onChange={() => onChange(c)}
                className="sr-only"
              />
              <span className="font-semibold">{copy.label}</span>
              <span className="text-sm text-muted group-has-[:checked]:text-ink">{copy.hint}</span>
            </label>
          );
        })}
      </div>
      {note}
      {error && (
        <p id={errId} className="mt-2 text-sm font-medium text-danger">
          {error}
        </p>
      )}
    </fieldset>
  );
}
