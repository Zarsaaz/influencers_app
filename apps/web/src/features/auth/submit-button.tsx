import { LoaderCircle } from "lucide-react";
import { buttonClasses } from "@/components/ui/button";

/** Full-width primary submit with a pending label; disabled while the request is in flight. */
export function SubmitButton({ pending, label, pendingLabel }: { pending: boolean; label: string; pendingLabel: string }) {
  return (
    <button type="submit" disabled={pending} aria-busy={pending} className={buttonClasses("volt", "md", "w-full")}>
      {pending ? (
        <>
          <LoaderCircle className="size-[18px] animate-spin" aria-hidden /> {pendingLabel}
        </>
      ) : (
        label
      )}
    </button>
  );
}
