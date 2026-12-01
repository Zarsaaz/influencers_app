"use client";

import { useMutation } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";

/** `POST /auth/resend-verification` (202). Rate limited to 3 per hour per user. */
export function useResendVerification() {
  return useMutation({
    mutationFn: () => unwrap(api.POST("/api/v1/auth/resend-verification")),
  });
}
