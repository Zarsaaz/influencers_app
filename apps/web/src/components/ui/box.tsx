import type { CSSProperties, ReactNode } from "react";
import { cn } from "@/lib/cn";

/**
 * Solid surface. `interactive` boxes lift and show the accent hard shadow on hover.
 * `accent` is any CSS colour, usually a token like "var(--pink)".
 */
export function Box({
  children,
  accent,
  interactive = false,
  className,
  as: Tag = "div",
}: {
  children: ReactNode;
  accent?: string;
  interactive?: boolean;
  className?: string;
  as?: "div" | "article" | "section" | "li";
}) {
  return (
    <Tag
      style={accent ? ({ "--accent": accent } as CSSProperties) : undefined}
      className={cn(
        "box",
        interactive &&
          "transition-[transform,box-shadow] duration-200 ease-out hover:-translate-y-1 hover:shadow-[6px_6px_0_0_var(--box-hover-shadow)]",
        className,
      )}
    >
      {children}
    </Tag>
  );
}
