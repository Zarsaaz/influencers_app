import { Fragment, type ReactNode } from "react";

/**
 * Like `fmt()`, but placeholders can be React nodes, so a number can be styled (mono) while the
 * words around it stay in the copy's own order: fmtNode("{date} se {change}", { change: <b>+3</b> }).
 */
export function fmtNode(template: string, vars: Record<string, ReactNode>): ReactNode {
  return template.split(/(\{\w+\})/g).map((part, i) => {
    const key = /^\{(\w+)\}$/.exec(part)?.[1];
    return <Fragment key={i}>{key && key in vars ? vars[key] : part}</Fragment>;
  });
}
