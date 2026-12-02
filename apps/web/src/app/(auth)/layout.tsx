import type { ReactNode } from "react";
import { AuthHeader } from "@/features/auth/auth-header";

/** Calm, centered layout for sign in / sign up / email links. */
export default function AuthLayout({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-h-dvh flex-col">
      <AuthHeader />
      <main id="main" tabIndex={-1} className="outline-none flex flex-1 justify-center px-4 pb-16 pt-4 md:items-center md:pb-24 md:pt-0">
        <div className="w-full max-w-md">{children}</div>
      </main>
    </div>
  );
}
