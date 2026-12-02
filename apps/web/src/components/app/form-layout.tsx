import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/**
 * Wide-screen frame for long forms (campaign, offer, creator profile): the form on the left and a
 * sticky side column (live preview, summary, the submit box) from xl. Below xl the side column
 * simply follows the form, so phones keep one column with the submit box last.
 */
export const asideGrid =
  "grid gap-6 xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start 2xl:grid-cols-[minmax(0,1fr)_25rem]";

/** The side column of `asideGrid`: stacked boxes that stay in view while the form scrolls. */
export const stickyAside = "flex min-w-0 flex-col gap-6 xl:sticky xl:top-24";

/**
 * The form's panels in two groups that sit side by side once the form's own column is wide enough
 * (a container query, so it works beside a sidebar of any width). Each group keeps its order, so
 * nothing jumps between columns while the form grows. Narrower, the groups stack: `first` then `second`.
 */
export function FormColumns({ first, second, className }: { first: ReactNode; second: ReactNode; className?: string }) {
  return (
    <div className={cn("@container/form min-w-0", className)}>
      {/* 48rem: at 1440px the form column (beside the sidebar and the 22rem aside) is ~50rem, so it
          already splits into two ~24rem columns instead of stretching inputs to 800px+. */}
      <div className="flex flex-col gap-6 @min-[48rem]/form:grid @min-[48rem]/form:grid-cols-2 @min-[48rem]/form:items-start">
        <div className="flex min-w-0 flex-col gap-6">{first}</div>
        <div className="flex min-w-0 flex-col gap-6">{second}</div>
      </div>
    </div>
  );
}
