import { Check } from "lucide-react";
import { cn } from "@/lib/cn";
import { site } from "@/lib/site";

export function Wordmark({ className }: { className?: string }) {
  return (
    <span className={cn("inline-flex items-baseline gap-[0.08em] leading-none", className)}>
      <span className="font-display font-extrabold tracking-[-0.04em]">{site.wordmark.first}</span>
      <span className="font-serif italic text-accent-text">{site.wordmark.second}</span>
      <span
        aria-hidden
        className="ml-[0.14em] inline-grid size-[0.52em] place-items-center self-center rounded-full border-2 border-ink bg-volt text-ink"
      >
        <Check className="size-[70%]" strokeWidth={4} />
      </span>
      <span className="sr-only">{site.name}</span>
    </span>
  );
}
