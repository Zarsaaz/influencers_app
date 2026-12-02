"use client";

import { useMutation } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import type { ReportInput } from "@/lib/api/types";

/** Report limits (SPEC §3, `domain::moderation`). */
export const REPORT_DETAILS_MIN = 10;
export const REPORT_DETAILS_MAX = 2000;

/**
 * `POST /reports`: a brand or creator reports another account, optionally about one of their deals.
 * 409 `duplicate_report` while the same report is still open; 422 for bad fields; 429 when rate limited.
 */
export function useCreateReport() {
  return useMutation({
    mutationFn: (body: ReportInput) => unwrap(api.POST("/api/v1/reports", { body })),
  });
}
