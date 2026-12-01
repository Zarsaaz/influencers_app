"use client";

import { ArrowRight, AtSign, Loader2, Mail, MapPin, Store } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useId, useState, type FormEvent, type ReactNode } from "react";
import { z } from "zod";
import { Confetti } from "@/components/confetti";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Magnetic, Reveal } from "@/components/ui/motion-bits";
import { Sticker } from "@/components/ui/sticker";
import { cn } from "@/lib/cn";
import { onWaitlistRole, type Role } from "@/lib/waitlist-role";

type Field = "email" | "instagram_handle" | "brand_name" | "city";
type Status = "idle" | "submitting" | "success";

// Mirrors the backend rules (backend/crates/domain). Server stays the source of truth.
const schema = z.discriminatedUnion("role", [
  z.object({
    role: z.literal("creator"),
    email: z.email().max(254),
    instagram_handle: z
      .string()
      .trim()
      .transform((v) => v.replace(/^@/, ""))
      .pipe(z.string().regex(/^[A-Za-z0-9._]{1,30}$/)),
    city: z.string().trim().max(60).optional(),
  }),
  z.object({
    role: z.literal("brand"),
    email: z.email().max(254),
    brand_name: z.string().trim().min(2).max(80),
    city: z.string().trim().max(60).optional(),
  }),
]);

export function Waitlist() {
  const all = useCopy();
  const t = all.waitlist;
  const [role, setRole] = useState<Role>("creator");
  const [status, setStatus] = useState<Status>("idle");
  const [errors, setErrors] = useState<Partial<Record<Field, string>>>({});
  const [formError, setFormError] = useState<string | null>(null);
  const [burst, setBurst] = useState(0);

  useEffect(() => onWaitlistRole(setRole), []);

  const fieldMessage: Record<Field, string> = {
    email: t.errors.email,
    instagram_handle: t.errors.instagram,
    brand_name: t.errors.brandName,
    city: t.errors.city,
  };

  async function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    setFormError(null);
    const fd = new FormData(e.currentTarget);
    const raw = {
      role,
      email: String(fd.get("email") ?? "").trim().toLowerCase(),
      instagram_handle: role === "creator" ? String(fd.get("instagram_handle") ?? "") : undefined,
      brand_name: role === "brand" ? String(fd.get("brand_name") ?? "") : undefined,
      city: String(fd.get("city") ?? "").trim() || undefined,
    };

    const parsed = schema.safeParse(raw);
    if (!parsed.success) {
      const next: Partial<Record<Field, string>> = {};
      for (const issue of parsed.error.issues) {
        const key = issue.path[0] as Field;
        if (key in fieldMessage) next[key] = fieldMessage[key];
      }
      setErrors(next);
      return;
    }
    setErrors({});
    setStatus("submitting");

    try {
      const res = await fetch("/api/v1/waitlist", {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify(parsed.data),
      });
      if (res.status === 202 || res.ok) {
        setStatus("success");
        setBurst((b) => b + 1);
        return;
      }
      if (res.status === 422) {
        const body = (await res.json().catch(() => null)) as { errors?: { field: string }[] } | null;
        const next: Partial<Record<Field, string>> = {};
        for (const err of body?.errors ?? []) {
          const key = err.field as Field;
          if (key in fieldMessage) next[key] = fieldMessage[key];
        }
        setErrors(next);
        if (!Object.keys(next).length) setFormError(t.errors.generic);
      } else if (res.status === 429) {
        setFormError(t.errors.rate);
      } else {
        setFormError(t.errors.generic);
      }
    } catch {
      setFormError(t.errors.generic);
    }
    setStatus("idle");
  }

  return (
    <section id="waitlist" className="mx-auto max-w-7xl scroll-mt-24 px-4 py-24 md:px-8 md:py-32">
      <div className="relative overflow-hidden rounded-[36px] border-2 border-ink bg-grape p-6 text-cream shadow-[10px_10px_0_0_var(--pop-shadow)] md:p-14">
        <div aria-hidden className="grid-lines absolute inset-0 opacity-60" />
        <div aria-hidden className="animate-blob absolute -right-20 -top-20 size-80 rounded-full bg-pink/40 blur-3xl" />
        <Confetti fireKey={burst} count={60} />

        <div className="relative grid gap-12 lg:grid-cols-[1fr_1.05fr] lg:items-center">
          <Reveal>
            <Sticker color="volt" rotate={-4}>
              ⚡ {t.kicker}
            </Sticker>
            <h2 className="mt-6 font-display text-[clamp(3rem,7vw,6rem)] font-extrabold leading-[0.88] tracking-[-0.05em]">
              {t.title}
            </h2>
            <p className="mt-5 max-w-md text-lg leading-relaxed text-cream/90">{t.sub}</p>
          </Reveal>

          <div className="relative rounded-[28px] border-2 border-ink bg-surface p-5 text-fg shadow-[6px_6px_0_0_var(--ink)] md:p-7">
            <AnimatePresence mode="wait" initial={false}>
              {status === "success" ? (
                <motion.div
                  key="ok"
                  initial={{ opacity: 0, scale: 0.9, rotate: -2 }}
                  animate={{ opacity: 1, scale: 1, rotate: 0 }}
                  exit={{ opacity: 0, scale: 0.95 }}
                  transition={{ type: "spring", stiffness: 260, damping: 18 }}
                  className="py-10 text-center"
                  role="status"
                >
                  <motion.div
                    initial={{ scale: 0, rotate: -40 }}
                    animate={{ scale: 1, rotate: -8 }}
                    transition={{ type: "spring", stiffness: 300, damping: 10, delay: 0.1 }}
                    className="mx-auto mb-6 w-fit rounded-2xl border-4 border-volt px-5 py-2 font-display text-3xl font-black text-volt light:border-ink light:bg-volt light:text-ink"
                  >
                    DEAL PAKKI ✓
                  </motion.div>
                  <h3 className="font-display text-3xl font-extrabold tracking-tight">{t.successTitle}</h3>
                  <p className="mt-2 text-muted">{t.successBody}</p>
                  <button
                    type="button"
                    onClick={() => setStatus("idle")}
                    className={buttonClasses("outline", "sm", "mt-8")}
                  >
                    {t.again}
                  </button>
                </motion.div>
              ) : (
                <motion.form
                  key="form"
                  noValidate
                  onSubmit={onSubmit}
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  className="space-y-4"
                >
                  <RoleSwitch role={role} setRole={setRole} labels={{ creator: all.how.creator, brand: all.how.brand }} />

                  <Input name="email" type="email" autoComplete="email" label={t.email} icon={<Mail />} error={errors.email} />

                  <AnimatePresence mode="popLayout" initial={false}>
                    {role === "creator" ? (
                      <motion.div key="ig" initial={{ opacity: 0, x: -24 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: 24 }}>
                        <Input name="instagram_handle" label={t.instagram} icon={<AtSign />} error={errors.instagram_handle} autoComplete="off" />
                      </motion.div>
                    ) : (
                      <motion.div key="brand" initial={{ opacity: 0, x: -24 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: 24 }}>
                        <Input name="brand_name" label={t.brandName} icon={<Store />} error={errors.brand_name} autoComplete="organization" />
                      </motion.div>
                    )}
                  </AnimatePresence>

                  <Input name="city" label={t.city} icon={<MapPin />} error={errors.city} autoComplete="address-level2" />

                  {formError && (
                    <p role="alert" className="rounded-2xl border-2 border-ink bg-chai px-4 py-3 text-sm font-semibold text-ink">
                      {formError}
                    </p>
                  )}

                  <Magnetic className="block w-full" strength={0.12}>
                    <button
                      type="submit"
                      disabled={status === "submitting"}
                      className={buttonClasses("volt", "lg", "w-full")}
                    >
                      {status === "submitting" ? (
                        <>
                          <Loader2 className="size-5 animate-spin" /> {t.submitting}
                        </>
                      ) : (
                        <>
                          {t.submit} <ArrowRight className="size-5" strokeWidth={2.5} />
                        </>
                      )}
                    </button>
                  </Magnetic>
                  <p className="text-center font-mono text-[11px] uppercase tracking-widest text-muted">{t.privacy}</p>
                </motion.form>
              )}
            </AnimatePresence>
          </div>
        </div>
      </div>
    </section>
  );
}

function RoleSwitch({
  role,
  setRole,
  labels,
}: {
  role: Role;
  setRole: (r: Role) => void;
  labels: Record<Role, string>;
}) {
  return (
    <div role="radiogroup" className="grid grid-cols-2 rounded-2xl bg-surface-2 p-1.5">
      {(["creator", "brand"] as const).map((id) => (
        <button
          key={id}
          type="button"
          role="radio"
          aria-checked={role === id}
          onClick={() => setRole(id)}
          className={cn(
            "relative z-10 h-12 rounded-xl font-display font-bold transition-colors",
            role === id ? "text-ink" : "text-muted hover:text-fg",
          )}
        >
          {role === id && (
            <motion.span
              layoutId="role-pill"
              className="absolute inset-0 -z-10 rounded-xl border-2 border-ink bg-pink"
              transition={{ type: "spring", stiffness: 420, damping: 32 }}
            />
          )}
          {labels[id]}
        </button>
      ))}
    </div>
  );
}

function Input({
  label,
  icon,
  error,
  className,
  ...props
}: {
  label: string;
  icon: ReactNode;
  error?: string;
  className?: string;
} & React.InputHTMLAttributes<HTMLInputElement>) {
  const id = useId();
  const errId = `${id}-err`;
  return (
    <div className={className}>
      <label htmlFor={id} className="mb-1.5 block text-sm font-semibold">
        {label}
      </label>
      <div
        className={cn(
          "flex h-14 items-center gap-3 rounded-2xl border-2 bg-bg px-4 transition-[border-color,box-shadow]",
          "focus-within:border-fg focus-within:shadow-[4px_4px_0_0_var(--focus)]",
          error ? "border-danger" : "border-line",
        )}
      >
        <span className="text-muted [&>svg]:size-[18px]" aria-hidden>
          {icon}
        </span>
        <input
          id={id}
          aria-invalid={Boolean(error)}
          aria-describedby={error ? errId : undefined}
          className="h-full w-full bg-transparent text-base outline-none placeholder:text-muted/60 focus-visible:outline-none"
          {...props}
        />
      </div>
      <AnimatePresence>
        {error && (
          <motion.p
            id={errId}
            initial={{ opacity: 0, y: -4, height: 0 }}
            animate={{ opacity: 1, y: 0, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            className="mt-1.5 text-sm font-medium text-danger"
          >
            {error}
          </motion.p>
        )}
      </AnimatePresence>
    </div>
  );
}
