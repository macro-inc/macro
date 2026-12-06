// a clause is a boolean over ONE target's fields; facets combine them
export type Leaf = { field: string; value: unknown };

export type TargetExpr =
  | Leaf
  | { not: TargetExpr }
  | { and: TargetExpr[] }
  | { or: TargetExpr[] };

export const eq = (field: string, value: unknown): Leaf => ({ field, value });
export const not = (expr: TargetExpr): TargetExpr => ({ not: expr });
export const and = (...exprs: TargetExpr[]): TargetExpr => ({ and: exprs });
export const or = (...exprs: TargetExpr[]): TargetExpr => ({ or: exprs });

export const clause = { eq, not, and, or };
