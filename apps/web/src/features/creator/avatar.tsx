"use client";

import { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/cn";

/**
 * Instagram profile picture with a solid initial tile when the URL is missing or fails
 * (Instagram CDN links expire, and mock URLs may not resolve).
 */
export function Avatar({
  src,
  name,
  className,
}: {
  src: string | null | undefined;
  name: string;
  className?: string;
}) {
  const [failed, setFailed] = useState(false);
  const ref = useRef<HTMLImageElement>(null);
  // An image that failed before hydration never fires onError for React: check once on mount.
  useEffect(() => {
    const img = ref.current;
    if (img && img.complete && img.naturalWidth === 0) setFailed(true);
  }, []);
  const initial = name.replace(/^@/, "").trim().charAt(0).toUpperCase() || "D";
  const showImage = Boolean(src) && !failed;

  return (
    <span
      className={cn(
        "relative grid shrink-0 place-items-center overflow-hidden rounded-full border-2 border-ink bg-lilac font-display font-extrabold text-ink",
        className,
      )}
      aria-hidden
    >
      {showImage ? (
        // Plain <img>: remote Instagram/mock hosts vary, and we need onError for the fallback tile.
        // eslint-disable-next-line @next/next/no-img-element
        <img
          ref={ref}
          src={src ?? undefined}
          alt=""
          referrerPolicy="no-referrer"
          decoding="async"
          onError={() => setFailed(true)}
          className="size-full object-cover"
        />
      ) : (
        <span>{initial}</span>
      )}
    </span>
  );
}
