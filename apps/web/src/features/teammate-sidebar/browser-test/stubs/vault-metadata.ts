// The team's password item names, from memory instead of the vault list read.
const NAMES: Record<string, string> = {
  'item-aws': 'AWS console',
  'item-github': 'GitHub deploy bot',
};

export function createVaultItemNames() {
  return (itemId: string): string | undefined => NAMES[itemId];
}
