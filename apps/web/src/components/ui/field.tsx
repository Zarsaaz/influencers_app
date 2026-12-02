"use client";

import { ChevronDown, Eye, EyeOff } from "lucide-react";
import {
  useId,
  useState,
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
} from "react";
import { useCopy } from "@/components/providers";
import { cn } from "@/lib/cn";

type FieldProps = {
  label: string;
  icon?: ReactNode;
  error?: string;
  hint?: string;
  /** Adds a show/hide toggle (use with type="password"). */
  revealable?: boolean;
} & InputHTMLAttributes<HTMLInputElement>;

/** Labelled input with inline error + hint. Errors are announced via aria-describedby. */
export function TextField({
  label,
  icon,
  error,
  hint,
  revealable,
  className,
  type,
  "aria-describedby": extraDescribedBy,
  ...props
}: FieldProps) {
  const t = useCopy().common;
  const id = useId();
  const [shown, setShown] = useState(false);
  const errId = `${id}-err`;
  const hintId = `${id}-hint`;
  // The hint is hidden while an error shows, so only the visible message is referenced; a caller's own
  // description (e.g. a suggestion below the field) is kept too.
  const describedBy =
    [error ? errId : null, hint && !error ? hintId : null, extraDescribedBy].filter(Boolean).join(" ") || undefined;

  return (
    <div className={className}>
      <label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
        {label}
      </label>
      <div
        // An input's frame, not a card (the detector reads any bordered box inside a box as one).
        data-impeccable-ignore="nested-cards"
        className={cn(
          "flex h-12 items-center gap-3 rounded-2xl border-2 bg-bg px-4 transition-[border-color,box-shadow] duration-150",
          "focus-within:border-fg focus-within:shadow-[3px_3px_0_0_var(--focus)]",
          error ? "border-danger" : "border-line",
        )}
      >
        {icon && (
          <span className="text-muted [&>svg]:size-[18px]" aria-hidden>
            {icon}
          </span>
        )}
        <input
          {...props}
          id={id}
          type={revealable ? (shown ? "text" : "password") : type}
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy}
          className="h-full min-w-0 flex-1 bg-transparent text-base outline-none placeholder:text-muted focus-visible:outline-none"
        />
        {revealable && (
          <button
            type="button"
            onClick={() => setShown((v) => !v)}
            aria-label={shown ? t.hidePassword : t.showPassword}
            aria-pressed={shown}
            className="-mr-2 grid size-10 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg"
          >
            {shown ? <EyeOff className="size-[18px]" /> : <Eye className="size-[18px]" />}
          </button>
        )}
      </div>
      {error && (
        <p id={errId} className="mt-1.5 text-sm font-medium text-danger">
          {error}
        </p>
      )}
      {hint && !error && (
        <p id={hintId} className="mt-1.5 text-sm text-muted">
          {hint}
        </p>
      )}
    </div>
  );
}

/** Shared frame for single-line controls (input, select): border, focus ring, error colour, disabled. */
const frameClass = (error?: string) =>
  cn(
    "flex h-12 items-center gap-3 rounded-2xl border-2 bg-bg px-4 transition-[border-color,box-shadow] duration-150",
    "focus-within:border-fg focus-within:shadow-[3px_3px_0_0_var(--focus)]",
    // The control itself, not any disabled descendant: a select's placeholder <option> is disabled too.
    "has-[:is(input,select):disabled]:cursor-not-allowed has-[:is(input,select):disabled]:border-dashed has-[:is(input,select):disabled]:bg-surface-2",
    error ? "border-danger" : "border-line",
  );

function FieldMessages({ id, error, hint }: { id: string; error?: string; hint?: ReactNode }) {
  return (
    <>
      {error && (
        <p id={`${id}-err`} className="mt-1.5 text-sm font-medium text-danger">
          {error}
        </p>
      )}
      {hint && !error && (
        <p id={`${id}-hint`} className="mt-1.5 text-sm text-muted">
          {hint}
        </p>
      )}
    </>
  );
}

function describedBy(id: string, error?: string, hint?: ReactNode) {
  return [error ? `${id}-err` : null, hint && !error ? `${id}-hint` : null].filter(Boolean).join(" ") || undefined;
}

type SelectFieldProps = {
  label: string;
  icon?: ReactNode;
  error?: string;
  hint?: ReactNode;
  placeholder?: string;
  options: { value: string; label: string }[];
} & SelectHTMLAttributes<HTMLSelectElement>;

/** Native select in the same frame as TextField (keyboard and screen readers work as usual). */
export function SelectField({ label, icon, error, hint, placeholder, options, className, ...props }: SelectFieldProps) {
  const id = useId();
  return (
    <div className={className}>
      <label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
        {label}
      </label>
      <div data-impeccable-ignore="nested-cards" className={cn(frameClass(error), "relative pr-0")}>
        {icon && (
          <span className="text-muted [&>svg]:size-[18px]" aria-hidden>
            {icon}
          </span>
        )}
        <select
          id={id}
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy(id, error, hint)}
          className="h-full min-w-0 flex-1 cursor-pointer appearance-none bg-transparent pr-11 text-base outline-none focus-visible:outline-none disabled:cursor-not-allowed disabled:text-muted [&>option]:bg-surface [&>option]:text-fg"
          {...props}
        >
          {placeholder && (
            <option value="" disabled>
              {placeholder}
            </option>
          )}
          {options.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
        <ChevronDown className="pointer-events-none absolute right-4 size-[18px] text-muted" aria-hidden />
      </div>
      <FieldMessages id={id} error={error} hint={hint} />
    </div>
  );
}

type TextAreaFieldProps = {
  label: string;
  error?: string;
  hint?: ReactNode;
  /** Shown at the bottom right, e.g. "120 / 1000". */
  counter?: string;
} & TextareaHTMLAttributes<HTMLTextAreaElement>;

export function TextAreaField({ label, error, hint, counter, className, ...props }: TextAreaFieldProps) {
  const id = useId();
  return (
    <div className={className}>
      <label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
        {label}
      </label>
      <textarea
        id={id}
        aria-invalid={error ? true : undefined}
        aria-describedby={describedBy(id, error, hint)}
        className={cn(
          "block min-h-28 w-full resize-y rounded-2xl border-2 bg-bg px-4 py-3 text-base leading-relaxed outline-none transition-[border-color,box-shadow] duration-150 placeholder:text-muted",
          "focus:border-fg focus:shadow-[3px_3px_0_0_var(--focus)] focus-visible:outline-none",
          error ? "border-danger" : "border-line",
        )}
        {...props}
      />
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <FieldMessages id={id} error={error} hint={hint} />
        </div>
        {counter && <p className="mt-1.5 shrink-0 font-mono text-xs tabular-nums text-muted">{counter}</p>}
      </div>
    </div>
  );
}
