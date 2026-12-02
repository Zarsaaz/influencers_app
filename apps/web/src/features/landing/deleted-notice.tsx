"use client";

import { CircleCheck, X } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { useCopy } from "@/components/providers";

/**
 * The calm "your account is deleted" note on the homepage after `DELETE /me` (`/?deleted=1`). It floats
 * at the bottom so the page itself stays as it is; closing it also drops the flag from the URL.
 */
export function DeletedNotice() {
  const all = useCopy();
  const t = all.deleted;
  const [open, setOpen] = useState(true);
  if (!open) return null;

  function dismiss() {
    setOpen(false);
    window.history.replaceState(null, "", "/");
  }

  return (
    <div className="fixed inset-x-3 bottom-3 z-40 md:inset-x-auto md:bottom-6 md:left-6 md:w-[28rem]">
      <div role="status" className="box flex items-start gap-4 rounded-3xl p-5 shadow-[6px_6px_0_0_var(--pop-shadow)]">
        <span className="grid size-10 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
          <CircleCheck className="size-5" />
        </span>
        <div className="min-w-0 flex-1">
          <p className="font-display text-lg font-bold leading-tight tracking-tight">{t.title}</p>
          <p className="mt-1 text-sm leading-relaxed text-muted">{t.body}</p>
          <Link
            href="/data-deletion"
            className="mt-2 inline-block text-sm font-semibold underline decoration-2 underline-offset-4 hover:text-accent-text"
          >
            {t.link}
          </Link>
        </div>
        <button
          type="button"
          onClick={dismiss}
          aria-label={t.close}
          className="tap-target relative -mr-1 -mt-1 grid size-9 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg"
        >
          <X className="size-5" aria-hidden />
        </button>
      </div>
    </div>
  );
}
