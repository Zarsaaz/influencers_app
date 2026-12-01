"use client";

import { Moon, Sun } from "lucide-react";
import { motion } from "motion/react";
import { usePrefs } from "@/components/providers";
import { cn } from "@/lib/cn";
import type { Lang } from "@/lib/site";

/**
 * EN / UR switch. `pillId` must be unique per mounted instance (it drives the sliding pill),
 * e.g. the app shell renders one in the top bar and one in the phone account menu.
 */
export function LangSwitch({ pillId = "lang-pill", className }: { pillId?: string; className?: string }) {
  const { t, lang, setLang } = usePrefs();
  const options: { id: Lang; label: string }[] = [
    { id: "en", label: "EN" },
    { id: "ur", label: "UR" },
  ];
  return (
    <div role="radiogroup" aria-label={t.nav.lang} className={cn("relative flex rounded-full bg-surface-2 p-1", className)}>
      {options.map((o) => (
        <button
          key={o.id}
          type="button"
          role="radio"
          aria-checked={lang === o.id}
          onClick={() => setLang(o.id)}
          // Ink text sits on the volt pill (a child layer the detector can't see), not on surface-2.
          data-impeccable-ignore="low-contrast"
          className={cn(
            "relative z-10 h-8 w-10 rounded-full text-xs font-bold tracking-wide transition-colors",
            lang === o.id ? "text-ink" : "text-muted hover:text-fg",
          )}
        >
          {lang === o.id && (
            <motion.span
              layoutId={pillId}
              className="absolute inset-0 -z-10 rounded-full bg-volt"
              transition={{ type: "spring", stiffness: 420, damping: 32 }}
            />
          )}
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** Sun / moon button that flips the theme cookie. */
export function ThemeToggle({ className }: { className?: string }) {
  const { t, theme, setTheme } = usePrefs();
  return (
    <button
      type="button"
      onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
      aria-label={t.nav.theme}
      className={cn(
        "grid size-10 place-items-center rounded-full text-fg transition-colors hover:bg-surface-2",
        className,
      )}
    >
      <motion.span
        key={theme}
        initial={{ rotate: -90, scale: 0.4, opacity: 0 }}
        animate={{ rotate: 0, scale: 1, opacity: 1 }}
        transition={{ type: "spring", stiffness: 300, damping: 18 }}
      >
        {theme === "dark" ? <Sun className="size-[18px]" /> : <Moon className="size-[18px]" />}
      </motion.span>
    </button>
  );
}
