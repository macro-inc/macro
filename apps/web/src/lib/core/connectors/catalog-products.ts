/**
 * What a catalog app's grant reaches, as a short line (`Drive, Docs,
 * Sheets`), when the catalog lists several products for it; `undefined` for
 * an app that is one product, whose name already says what it is.
 */
export function catalogProductsLine(
  app: { products?: readonly string[] } | undefined
): string | undefined {
  const products = (app?.products ?? [])
    .map((product) => product.trim())
    .filter(Boolean);
  return products.length > 0 ? products.join(', ') : undefined;
}
