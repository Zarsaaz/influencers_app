"use client";

import { Moon, Sun } from "lucide-react";
import { motion } from "motion/react";
import { useRef, type KeyboardEvent } from "react";
import { usePrefs } from "@/components/providers";
import { cn } from "@/lib/cn";
import type { Lang } from "@/lib/site";

const LANGS: { id: Lang; label: string }[] = [
  { id: "en", label: "EN" },
  { id: "ur", label: "UR" },
];

/**
 * EN / UR switch, a radio group (one tab stop, arrow keys move and select). `pillId` must be unique
 * per mounted instance (it drives the sliding pill), e.g. the app shell renders one in the top bar
 * and one in the phone account menu.
 */
export function LangSwitch({ pillId = "lang-pill", className }: { pillId?: string; className?: string }) {
  const { t, lang, setLang } = usePrefs();
  const refs = useRef<Partial<Record<Lang, HTMLButtonElement | null>>>({});

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const i = LANGS.findIndex((o) => o.id === lang);
    const step = e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 1;
    const next = e.key === "Home" ? 0 : e.key === "End" ? LANGS.length - 1 : (i + step + LANGS.length) % LANGS.length;
    const id = LANGS[next]?.id ?? "en";
    setLang(id);
    refs.current[id]?.focus();
  }

  return (
    <div
      role="radiogroup"
      aria-label={t.nav.lang}
      onKeyDown={onKeyDown}
      className={cn("relative flex rounded-full bg-surface-2 p-1", className)}
    >
      {LANGS.map((o) => (
        <button
          key={o.id}
          ref={(el) => {
            refs.current[o.id] = el;
          }}
          type="button"
          role="radio"
          aria-checked={lang === o.id}
          tabIndex={lang === o.id ? 0 : -1}
          onClick={() => setLang(o.id)}
          // Ink text sits on the volt pill (a child layer the detector can't see), not on surface-2.
          data-impeccable-ignore="low-contrast"
          className={cn(
            "tap-target relative z-10 h-8 w-11 rounded-full text-xs font-bold tracking-wide transition-colors",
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

/** Sun / moon button that flips the theme cookie. Its name says what it will do. */
export function ThemeToggle({ className }: { className?: string }) {
  const { t, theme, setTheme } = usePrefs();
  return (
    <button
      type="button"
      onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
      aria-label={theme === "dark" ? t.nav.themeToLight : t.nav.themeToDark}
      className={cn(
        "tap-target relative grid size-10 place-items-center rounded-full text-fg transition-colors hover:bg-surface-2",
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
