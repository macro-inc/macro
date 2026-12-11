/**
 * A value CRM settings keep across a remount of their route, such as the open
 * page or an unsaved rules edit. `restored` is read once, when the view sets
 * up; `keep(undefined)` forgets the value.
 */
export type KeptValue<T> = {
  restored: T | undefined;
  keep(value: T | undefined): void;
};

/**
 * Where CRM settings keep their place: the history entry they show in, held in
 * memory only. Settings without a place start over each time they mount.
 */
export type SettingsPlace = {
  slot<T>(key: string): KeptValue<T>;
};
