/** Fills `{name}` placeholders: fmt("Hi, {name}.", { name: "Ali" }) → "Hi, Ali." */
export function fmt(template: string, vars: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) => (key in vars ? String(vars[key]) : match));
}
