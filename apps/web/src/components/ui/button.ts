import { cn } from "@/lib/cn";

export type ButtonVariant = "volt" | "pink" | "outline" | "ghost";
export type ButtonSize = "sm" | "md" | "lg";

const variants: Record<ButtonVariant, string> = {
  // Hard offset shadow: pink under volt (dark), ink in light mode
  volt: "bg-volt text-ink border-ink [--btn-shadow:var(--pink)] light:[--btn-shadow:var(--ink)]",
  pink: "bg-pink text-ink border-ink [--btn-shadow:var(--volt)] light:[--btn-shadow:var(--ink)]",
  outline:
    "bg-surface text-fg border-line [--btn-shadow:var(--violet)] light:[--btn-shadow:var(--ink)] dark:border-fg/40",
  ghost: "bg-transparent text-fg border-transparent shadow-none hover:bg-surface-2",
};

const sizes: Record<ButtonSize, string> = {
  sm: "h-10 px-4 text-sm",
  md: "h-12 px-6 text-[15px]",
  lg: "h-14 px-7 text-base md:h-16 md:px-9 md:text-lg",
};

/** Shared button classes so links and buttons look identical. */
export function buttonClasses(variant: ButtonVariant = "volt", size: ButtonSize = "md", className?: string) {
  return cn(
    // `tap-target` keeps the small (40px) size at a 44px hit area on touch screens.
    "tap-target relative inline-flex select-none items-center justify-center gap-2 rounded-full border-2 font-display font-bold tracking-tight",
    "shadow-[4px_4px_0_0_var(--btn-shadow)] transition-[transform,box-shadow] duration-150 ease-out",
    "hover:-translate-x-0.5 hover:-translate-y-0.5 hover:shadow-[6px_6px_0_0_var(--btn-shadow)]",
    "active:translate-x-[3px] active:translate-y-[3px] active:shadow-[1px_1px_0_0_var(--btn-shadow)]",
    "disabled:pointer-events-none disabled:opacity-60",
    variants[variant],
    sizes[size],
    className,
  );
}
