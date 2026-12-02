import type { Metadata } from "next";
import type { ReactNode } from "react";

/** The owner console (SPEC §17) is private: never indexed, never followed. */
export const metadata: Metadata = {
  title: { default: "Owner console", template: "%s · Owner console" },
  robots: { index: false, follow: false, nocache: true, googleBot: { index: false, follow: false } },
};

export default function OwnerRootLayout({ children }: { children: ReactNode }) {
  return children;
}
