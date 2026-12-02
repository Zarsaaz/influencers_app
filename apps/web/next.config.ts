import type { NextConfig } from "next";

// Server-side only: where the Rust API lives. Browser always calls same-origin /api/*,
// so session cookies stay first-party and we avoid CORS in the browser entirely.
const API_INTERNAL_URL = process.env.API_INTERNAL_URL ?? "http://localhost:8080";
const isProd = process.env.NODE_ENV === "production";

const securityHeaders = [
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "X-Frame-Options", value: "DENY" },
  { key: "Referrer-Policy", value: "strict-origin-when-cross-origin" },
  { key: "Permissions-Policy", value: "camera=(), microphone=(), geolocation=(), payment=()" },
  { key: "Cross-Origin-Opener-Policy", value: "same-origin" },
  ...(isProd
    ? [{ key: "Strict-Transport-Security", value: "max-age=63072000; includeSubDomains; preload" }]
    : []),
  // TODO(phase-2): nonce-based Content-Security-Policy via proxy.ts once auth pages land.
];

const nextConfig: NextConfig = {
  // Self-contained server (`.next/standalone`) for the production Docker image (apps/web/Dockerfile).
  output: "standalone",
  reactStrictMode: true,
  poweredByHeader: false,
  async rewrites() {
    return [{ source: "/api/:path*", destination: `${API_INTERNAL_URL}/api/:path*` }];
  },
  async headers() {
    return [
      { source: "/:path*", headers: securityHeaders },
      // The owner console (SPEC §17) stays out of every index, even if a link to it leaks.
      { source: "/owner/:path*", headers: [{ key: "X-Robots-Tag", value: "noindex, nofollow" }] },
    ];
  },
};

export default nextConfig;
