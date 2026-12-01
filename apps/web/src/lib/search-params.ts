/** Next.js page `searchParams` values can be repeated; most pages want the first one. */
export type SearchParams = Record<string, string | string[] | undefined>;

export function one(value: string | string[] | undefined): string | undefined {
  return Array.isArray(value) ? value[0] : value;
}
