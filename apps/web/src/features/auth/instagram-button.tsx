import { ArrowRight } from "lucide-react";
import { buttonClasses, type ButtonVariant } from "@/components/ui/button";
import { cn } from "@/lib/cn";

/**
 * Starts the Instagram OAuth flow. A plain <a>, not <Link>: the API answers with a 302 to Instagram
 * (or the mock authorize page in development), so it must be a full navigation.
 */
export function InstagramButton({
  label,
  next,
  variant = "pink",
  className,
}: {
  label: string;
  next: string;
  variant?: ButtonVariant;
  className?: string;
}) {
  const href = `/api/v1/auth/instagram/start?next=${encodeURIComponent(next).replace(/%2F/gi, "/")}`;
  return (
    <a href={href} className={buttonClasses(variant, "md", cn("w-full", className))}>
      {label} <ArrowRight className="size-[18px]" strokeWidth={2.5} />
    </a>
  );
}
