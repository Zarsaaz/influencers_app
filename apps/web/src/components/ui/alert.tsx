import { CircleAlert, CircleCheck, Info } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

type Tone = "error" | "success" | "info";

const tones: Record<Tone, { box: string; icon: ReactNode }> = {
  // Solid bright fills always carry ink text (AA in both themes).
  error: { box: "border-ink bg-chai text-ink", icon: <CircleAlert /> },
  success: { box: "border-ink bg-volt text-ink", icon: <CircleCheck /> },
  info: { box: "border-line bg-surface-2 text-fg", icon: <Info /> },
};

/** Form-level message. Errors use role="alert" so screen readers announce them immediately. */
export function Alert({
  tone = "error",
  title,
  children,
  action,
  className,
}: {
  tone?: Tone;
  title?: string;
  children?: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  const { box, icon } = tones[tone];
  return (
    <div
      role={tone === "error" ? "alert" : "status"}
      className={cn("flex gap-3 rounded-2xl border-2 px-4 py-3 text-sm", box, className)}
    >
      <span className="mt-0.5 shrink-0 [&>svg]:size-[18px]" aria-hidden>
        {icon}
      </span>
      <div className="min-w-0 flex-1 space-y-1">
        {title && <p className="font-semibold">{title}</p>}
        {children && <div className="leading-relaxed">{children}</div>}
        {action && <div className="pt-2">{action}</div>}
      </div>
    </div>
  );
}
