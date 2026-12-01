import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

export type StickerColor = "volt" | "pink" | "lilac" | "chai" | "cream";

const colors: Record<StickerColor, string> = {
  volt: "bg-volt",
  pink: "bg-pink",
  lilac: "bg-lilac",
  chai: "bg-chai",
  cream: "bg-cream",
};

/**
 * Slightly tilted, hard-shadowed label. Ink text on solid bright fills (all pass WCAG AA).
 * Pass a lucide icon as `icon` — never an emoji or unicode glyph.
 */
export function Sticker({
  children,
  icon,
  color = "volt",
  rotate = 0,
  className,
}: {
  children: ReactNode;
  icon?: ReactNode;
  color?: StickerColor;
  rotate?: number;
  className?: string;
}) {
  return (
    <span
      style={{ rotate: `${rotate}deg` }}
      className={cn(
        "inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border-2 border-ink px-3 py-1",
        "font-display text-[12px] font-bold uppercase tracking-wide text-ink",
        "shadow-[3px_3px_0_0_var(--pop-shadow)] [&>svg]:size-3.5 [&>svg]:shrink-0",
        colors[color],
        className,
      )}
    >
      {icon}
      {children}
    </span>
  );
}
