"use client";

import { useEffect } from "react";
import { ErrorState } from "@/components/app/error-state";

/** Catches errors in nested layouts too, e.g. the app shell when `GET /me` can't reach the API. */
export default function RootError({ error, retry }: { error: unknown; retry: () => void }) {
  useEffect(() => {
    console.error(error);
  }, [error]);
  return (
    <main id="main" tabIndex={-1} className="outline-none grid min-h-dvh place-items-center px-4 py-16">
      <ErrorState retry={retry} />
    </main>
  );
}
