"use client";

import { Eye, EyeOff } from "lucide-react";
import { useId, useState, type InputHTMLAttributes, type ReactNode } from "react";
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
export function TextField({ label, icon, error, hint, revealable, className, type, ...props }: FieldProps) {
  const t = useCopy().common;
  const id = useId();
  const [shown, setShown] = useState(false);
  const errId = `${id}-err`;
  const hintId = `${id}-hint`;
  const describedBy = [error ? errId : null, hint ? hintId : null].filter(Boolean).join(" ") || undefined;

  return (
    <div className={className}>
      <label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
        {label}
      </label>
      <div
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
          id={id}
          type={revealable ? (shown ? "text" : "password") : type}
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy}
          className="h-full min-w-0 flex-1 bg-transparent text-base outline-none placeholder:text-muted focus-visible:outline-none"
          {...props}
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
