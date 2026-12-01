/**
 * Light client-side checks so common mistakes get a localized message before a round trip.
 * The API stays the source of truth (it also rejects common passwords).
 */
export const PASSWORD_MIN = 10;
export const PASSWORD_MAX = 128;

export function isEmail(value: string): boolean {
  return value.length <= 254 && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value);
}

export function isPasswordLength(value: string): boolean {
  return value.length >= PASSWORD_MIN && value.length <= PASSWORD_MAX;
}

export function formValue(form: FormData, name: string): string {
  const v = form.get(name);
  return typeof v === "string" ? v : "";
}
