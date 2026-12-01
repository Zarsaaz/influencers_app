"use client";

import { useEffect } from "react";
import { ErrorState } from "@/components/app/error-state";

/** Errors inside an app page: the shell stays, the page area shows a retry. */
export default function AppError({ error, retry }: { error: unknown; retry: () => void }) {
  useEffect(() => {
    console.error(error);
  }, [error]);
  return <ErrorState retry={retry} />;
}
