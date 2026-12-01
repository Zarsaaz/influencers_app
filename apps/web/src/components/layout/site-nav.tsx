"use client";

import { Moon, Sun } from "lucide-react";
import { motion, useMotionValueEvent, useScroll, useSpring } from "motion/react";
import Link from "next/link";
import { useState } from "react";
import { cn } from "@/lib/cn";
import type { Lang } from "@/lib/site";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Wordmark } from "./wordmark";

export function SiteNav() {
  const { t, lang, setLang, theme, setTheme } = usePrefs();
  const { scrollY, scrollYProgress } = useScroll();
  const progress = useSpring(scrollYProgress, { stiffness: 160, damping: 30 });
  const [hidden, setHidden] = useState(false);

  // Hide on scroll down, reveal on scroll up
  useMotionValueEvent(scrollY, "change", (y) => {
    const prev = scrollY.getPrevious() ?? 0;
    setHidden(y > prev && y > 240);
  });

  const links = [
    { href: "#how", label: t.nav.creators },
    { href: "#trust", label: t.nav.brands },
    { href: "#sparks", label: t.nav.sparks },
    { href: "#faq", label: t.nav.faq },
  ];

  return (
    <>
      <motion.div
        aria-hidden
        className="fixed inset-x-0 top-0 z-[60] h-1 origin-left bg-volt"
        style={{ scaleX: progress }}
      />
      <motion.header
        animate={{ y: hidden ? -110 : 0 }}
        transition={{ type: "spring", stiffness: 300, damping: 32 }}
        className="fixed inset-x-0 top-3 z-50 px-3 md:top-5"
      >
        <nav
          aria-label="Main"
          className="mx-auto flex h-14 max-w-6xl items-center gap-2 rounded-full border-[length:var(--box-border)] border-line bg-surface pl-5 pr-2 shadow-[var(--box-shadow-rest)] md:h-16 md:pl-6"
        >
          <Link href="/" className="mr-auto text-2xl md:text-[28px]" aria-label="Home">
            <Wordmark />
          </Link>

          <ul className="hidden items-center gap-1 lg:flex">
            {links.map((l) => (
              <li key={l.href}>
                <a
                  href={l.href}
                  className="rounded-full px-3.5 py-2 text-sm font-medium text-muted transition-colors hover:bg-surface-2 hover:text-fg"
                >
                  {l.label}
                </a>
              </li>
            ))}
          </ul>

          <LangSwitch lang={lang} setLang={setLang} label={t.nav.lang} />

          <button
            type="button"
            onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
            aria-label={t.nav.theme}
            className="grid size-10 place-items-center rounded-full text-fg transition-colors hover:bg-surface-2"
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

          <a href="#waitlist" className={buttonClasses("volt", "sm", "hidden sm:inline-flex")}>
            {t.nav.cta}
          </a>
        </nav>
      </motion.header>
    </>
  );
}

function LangSwitch({ lang, setLang, label }: { lang: Lang; setLang: (l: Lang) => void; label: string }) {
  const options: { id: Lang; label: string }[] = [
    { id: "en", label: "EN" },
    { id: "ur", label: "UR" },
  ];
  return (
    <div role="radiogroup" aria-label={label} className="relative flex rounded-full bg-surface-2 p-1">
      {options.map((o) => (
        <button
          key={o.id}
          type="button"
          role="radio"
          aria-checked={lang === o.id}
          onClick={() => setLang(o.id)}
          className={cn(
            "relative z-10 h-8 w-10 rounded-full text-xs font-bold tracking-wide transition-colors",
            lang === o.id ? "text-ink" : "text-muted hover:text-fg",
          )}
        >
          {lang === o.id && (
            <motion.span
              layoutId="lang-pill"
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
