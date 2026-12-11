export type ManagedEmailLabel = { id: string; name: string };

/** Gmail and Outlook refuse a second label whose name differs only in case. */
export function labelNameTaken(
  labels: readonly ManagedEmailLabel[],
  name: string,
  exceptId?: string
): boolean {
  const key = name.trim().toLocaleLowerCase();
  return (
    key.length > 0 &&
    labels.some(
      (label) => label.id !== exceptId && label.name.toLocaleLowerCase() === key
    )
  );
}
