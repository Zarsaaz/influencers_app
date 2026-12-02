"use client";

import { LoaderCircle, Star } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextAreaField } from "@/components/ui/field";
import { fmt } from "@/i18n/format";
import { ApiError } from "@/lib/api/client";
import { fieldErrors, problemMessage } from "@/lib/api/problem";
import type { Deal, Review } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatKarachiDate } from "@/lib/numbers";
import { useCreateReview } from "./api";
import { STAR_OFF, STAR_ON, StarRow } from "./rating";

/** `domain::review::COMMENT_MAX_LEN`. */
export const REVIEW_COMMENT_MAX = 500;

/**
 * 1 to 5 stars as a native radio group: Tab reaches it, arrow keys move and pick, and each star
 * says its number and meaning to screen readers. Hovering previews the score.
 */
export function StarInput({
  value,
  onChange,
  error,
}: {
  value: number;
  onChange: (n: number) => void;
  error?: string;
}) {
  const t = usePrefs().t.review;
  const name = useId();
  const errorId = `${name}-err`;
  const [hover, setHover] = useState(0);
  const shown = hover || value;
  const word = shown ? t.starWords[shown - 1] : null;

  return (
    <fieldset
      role="radiogroup"
      aria-labelledby={`${name}-legend`}
      aria-describedby={error ? errorId : undefined}
      aria-invalid={error ? true : undefined}
    >
      <legend id={`${name}-legend`} className="mb-1.5 text-sm font-semibold">
        {t.starsLabel}
      </legend>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <div className="-ml-1.5 flex" onMouseLeave={() => setHover(0)}>
          {[1, 2, 3, 4, 5].map((n) => (
            <label
              key={n}
              onMouseEnter={() => setHover(n)}
              className={cn(
                "grid size-11 cursor-pointer place-items-center rounded-full transition-transform duration-150 ease-out motion-safe:active:scale-90",
                "has-[input:focus-visible]:outline has-[input:focus-visible]:outline-[3px] has-[input:focus-visible]:outline-offset-0 has-[input:focus-visible]:outline-[var(--focus)]",
              )}
            >
              <input
                type="radio"
                name={name}
                value={n}
                checked={value === n}
                onChange={() => {
                  // Arrow keys move the pick: drop a stale hover preview so the stars show it.
                  setHover(0);
                  onChange(n);
                }}
                className="sr-only"
              />
              <Star
                className={cn("size-8 transition-colors duration-100", n <= shown ? STAR_ON : STAR_OFF)}
                strokeWidth={1.75}
                aria-hidden
              />
              <span className="sr-only">
                {fmt(n === 1 ? t.star : t.stars, { n })}, {t.starWords[n - 1]}
              </span>
            </label>
          ))}
        </div>
        <span aria-hidden className={cn("text-sm font-semibold", !word && "text-muted")}>
          {word ?? " "}
        </span>
      </div>
      {error && (
        <p id={errorId} className="mt-1.5 text-sm font-medium text-danger">
          {error}
        </p>
      )}
    </fieldset>
  );
}

function otherName(deal: Deal): string {
  return deal.viewer_role === "brand" ? deal.creator.display_name : deal.brand.brand_name;
}

/** The inline review form (no modal: it neither interrupts nor needs protected focus). */
function ReviewForm({ deal, onPosted }: { deal: Deal; onPosted: () => void }) {
  const { t: all } = usePrefs();
  const t = all.review;
  const name = otherName(deal);
  const mutation = useCreateReview(deal);
  const [rating, setRating] = useState(0);
  const [comment, setComment] = useState("");
  const [errors, setErrors] = useState<{ rating?: string; comment?: string }>({});

  function submit(event: FormEvent) {
    event.preventDefault();
    if (mutation.isPending) return;
    const text = comment.trim();
    const next: typeof errors = {};
    if (rating < 1 || rating > 5) next.rating = t.ratingRequired;
    if (text.length > REVIEW_COMMENT_MAX) next.comment = fmt(t.commentLong, { max: REVIEW_COMMENT_MAX });
    setErrors(next);
    if (next.rating || next.comment) return;
    mutation.mutate({ rating, comment: text || null }, { onSuccess: onPosted });
  }

  const server = fieldErrors(mutation.error);
  const code = mutation.error instanceof ApiError ? mutation.error.code : null;
  const conflict = code === "already_reviewed" ? t.alreadyReviewed : code === "invalid_state" ? t.notCompleted : null;
  const formError = mutation.isError && !server.rating && !server.comment && !conflict ? problemMessage(mutation.error, all) : null;

  return (
    <form onSubmit={submit} noValidate className="space-y-5">
      <div>
        <h3 className="font-display text-xl font-bold leading-tight tracking-tight">{fmt(t.rateTitle, { name })}</h3>
        <p className="mt-1 max-w-[60ch] text-sm leading-relaxed text-muted">{fmt(t.rateSub[deal.viewer_role], { name })}</p>
      </div>
      <StarInput
        value={rating}
        onChange={(n) => {
          setRating(n);
          setErrors((e) => ({ ...e, rating: undefined }));
        }}
        error={errors.rating ?? (server.rating ? t.ratingRequired : undefined)}
      />
      <TextAreaField
        label={t.commentLabel}
        value={comment}
        rows={3}
        onChange={(e) => {
          setComment(e.target.value);
          setErrors((er) => ({ ...er, comment: undefined }));
        }}
        placeholder={t.commentPlaceholder[deal.viewer_role]}
        error={errors.comment ?? (server.comment ? fmt(t.commentLong, { max: REVIEW_COMMENT_MAX }) : undefined)}
        counter={`${comment.trim().length} / ${REVIEW_COMMENT_MAX}`}
      />
      <div aria-live="polite" className="empty:hidden">
        {conflict && <Alert tone="info">{conflict}</Alert>}
        {formError && <Alert tone="error">{formError}</Alert>}
      </div>
      <button type="submit" disabled={mutation.isPending} className={buttonClasses("volt", "md")}>
        {mutation.isPending ? <LoaderCircle className="size-[18px] animate-spin" aria-hidden /> : <Star className="size-[18px]" aria-hidden />}
        {mutation.isPending ? t.posting : t.submit}
      </button>
    </form>
  );
}

function ReviewItem({ review, heading }: { review: Review; heading: string }) {
  const t = usePrefs().t.review;
  return (
    <li className="rounded-2xl bg-surface-2 px-4 py-3.5">
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
        <p className="text-sm font-semibold">{heading}</p>
        <time dateTime={review.created_at} className="font-mono text-xs text-muted">
          {formatKarachiDate(review.created_at)}
        </time>
      </div>
      <StarRow value={review.rating} className="mt-1.5" />
      <p
        className={cn(
          "mt-1.5 max-w-[65ch] whitespace-pre-line leading-relaxed [overflow-wrap:anywhere]",
          !review.comment && "text-sm text-muted",
        )}
      >
        {review.comment ?? t.noComment}
      </p>
    </li>
  );
}

/**
 * Reviews in the deal room (SPEC §4: after `completed`, once per side): the form while the viewer
 * may still review, then both sides' reviews as they come in.
 */
export function ReviewsPanel({ deal, className }: { deal: Deal; className?: string }) {
  const t = usePrefs().t.review;
  const [justPosted, setJustPosted] = useState(false);
  const postedRef = useRef<HTMLDivElement>(null);
  const name = otherName(deal);
  const mine = deal.reviews.find((r) => r.reviewer_role === deal.viewer_role);
  const showPosted = justPosted && Boolean(mine);
  // The form (and its focused submit button) is gone once the review lands: focus the confirmation.
  useEffect(() => {
    if (showPosted) postedRef.current?.focus();
  }, [showPosted]);
  if (deal.status !== "completed" && deal.reviews.length === 0) return null;

  const theirs = deal.reviews.find((r) => r.reviewer_role !== deal.viewer_role);

  return (
    <Panel title={t.title} className={className}>
      <div className="space-y-5">
        {deal.can_review && <ReviewForm deal={deal} onPosted={() => setJustPosted(true)} />}
        {showPosted && (
          <div ref={postedRef} tabIndex={-1} className="max-w-xl outline-none">
            <Alert tone="success">{t.posted}</Alert>
          </div>
        )}
        {(mine || theirs) && (
          <ul className="space-y-3">
            {mine && <ReviewItem review={mine} heading={t.yours} />}
            {theirs && <ReviewItem review={theirs} heading={fmt(t.theirs, { name })} />}
          </ul>
        )}
        {mine && !theirs && deal.status === "completed" && <p className="text-sm text-muted">{fmt(t.waiting, { name })}</p>}
      </div>
    </Panel>
  );
}
