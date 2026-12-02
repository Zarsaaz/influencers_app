"use client";

import { motion, useMotionValueEvent, useScroll, useSpring } from "motion/react";
import Link from "next/link";
import { useState } from "react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Logo } from "./logo";
import { LangSwitch, ThemeToggle } from "./prefs-controls";

/**
 * `home` is the signed-in user's dashboard, decided on the server; null when signed out.
 * `anchorBase` prefixes the section links: "" on the landing page, "/" on other public pages.
 */
export function SiteNav({ home = null, anchorBase = "" }: { home?: string | null; anchorBase?: string }) {
  const { t } = usePrefs();
  const { scrollY, scrollYProgress } = useScroll();
  const progress = useSpring(scrollYProgress, { stiffness: 160, damping: 30 });
  const [hidden, setHidden] = useState(false);
  // Never hide while a link or control in it has keyboard focus (focus must stay visible).
  const [focusWithin, setFocusWithin] = useState(false);

  // Hide on scroll down, reveal on scroll up
  useMotionValueEvent(scrollY, "change", (y) => {
    const prev = scrollY.getPrevious() ?? 0;
    setHidden(y > prev && y > 240);
  });

  const links = [
    { href: `${anchorBase}#how`, label: t.nav.creators },
    { href: `${anchorBase}#trust`, label: t.nav.brands },
    { href: `${anchorBase}#sparks`, label: t.nav.sparks },
    { href: `${anchorBase}#faq`, label: t.nav.faq },
  ];

  return (
    <>
      <motion.div
        aria-hidden
        className="fixed inset-x-0 top-0 z-[60] h-1 origin-left bg-volt"
        style={{ scaleX: progress }}
      />
      <motion.header
        animate={{ y: hidden && !focusWithin ? -110 : 0 }}
        transition={{ type: "spring", stiffness: 300, damping: 32 }}
        onFocus={() => setFocusWithin(true)}
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setFocusWithin(false);
        }}
        className="fixed inset-x-0 top-3 z-50 px-3 md:top-5"
      >
        <nav
          aria-label={t.nav.main}
          className="mx-auto flex h-14 max-w-6xl items-center gap-2 rounded-full border-[length:var(--box-border)] border-line bg-surface pl-5 pr-2 shadow-[var(--box-shadow-rest)] md:h-16 md:pl-6"
        >
          <Link href="/" className="mr-auto text-2xl md:text-[28px]" aria-label={t.nav.home}>
            <Logo />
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

          <LangSwitch />
          {/* Phones: language + one action fit; the theme toggle joins from sm up. */}
          <ThemeToggle className="hidden sm:grid" />

          {home ? (
            <Link href={home} className={buttonClasses("volt", "sm", "whitespace-nowrap")}>
              {t.nav.dashboard}
            </Link>
          ) : (
            <>
              <Link href="/signin" className={buttonClasses("volt", "sm", "whitespace-nowrap sm:hidden")}>
                {t.nav.signIn}
              </Link>
              <Link
                href="/signin"
                className="hidden h-10 items-center whitespace-nowrap rounded-full px-3.5 text-sm font-semibold text-fg transition-colors hover:bg-surface-2 sm:inline-flex"
              >
                {t.nav.signIn}
              </Link>
              <Link href="/signup" className={buttonClasses("volt", "sm", "hidden whitespace-nowrap sm:inline-flex")}>
                {t.nav.getStarted}
              </Link>
            </>
          )}
        </nav>
      </motion.header>
    </>
  );
}
