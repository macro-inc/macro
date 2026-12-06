import type { SoupApiItem } from '@service-storage/generated/schemas';

export interface SoupTransaction {
  rollback(): void;
}

export type SoupEntityTag = SoupApiItem['tag'];
