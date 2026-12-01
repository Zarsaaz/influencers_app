export type Role = "creator" | "brand";

const EVENT = "waitlist:role";

/** Hero/pricing CTAs pre-select the waitlist role and scroll to the form. */
export function goToWaitlist(role: Role) {
  window.dispatchEvent(new CustomEvent<Role>(EVENT, { detail: role }));
  document.getElementById("waitlist")?.scrollIntoView({ behavior: "smooth", block: "start" });
}

export function onWaitlistRole(handler: (role: Role) => void) {
  const listener = (e: Event) => handler((e as CustomEvent<Role>).detail);
  window.addEventListener(EVENT, listener);
  return () => window.removeEventListener(EVENT, listener);
}
