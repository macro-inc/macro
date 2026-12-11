/**
 * PowerPoint's color picker: theme grid, standard colors, recent colors,
 * none, custom, and the Eyedropper.
 */

import {
  PopoverItem,
  PopoverLabel,
} from '@core/component/OfficeRibbon/controls';
import { fireAndForget } from '@core/util/fireAndForget';
import Eyedropper from '@icon/system/regular/eyedropper.svg';
import { createSignal, For, Show } from 'solid-js';
import type { Swatch } from '../../core/palette';

/** The browser's screen color picker (Chromium), where there is one. */
interface EyeDropperApi {
  open: () => Promise<{ sRGBHex: string }>;
}
const eyeDropper = (): (new () => EyeDropperApi) | undefined =>
  (window as unknown as { EyeDropper?: new () => EyeDropperApi }).EyeDropper;

/** `#rrggbb` or `rgb(r, g, b)` as `RRGGBB`. */
function toHex(css: string): string | undefined {
  const hex = /^#?([0-9a-f]{6})$/i.exec(css.trim());
  if (hex) return hex[1].toUpperCase();
  const rgb = /^rgba?\((\d+),\s*(\d+),\s*(\d+)/i.exec(css.trim());
  if (!rgb) return undefined;
  return rgb
    .slice(1, 4)
    .map((v) => Math.min(255, Number(v)).toString(16).padStart(2, '0'))
    .join('')
    .toUpperCase();
}

const RECENT_KEY = 'pptx-recent-colors';
const isHex = (v: unknown): v is string =>
  typeof v === 'string' && /^[0-9A-F]{6}$/.test(v);

function loadRecent(): string[] {
  try {
    const stored: unknown = JSON.parse(
      localStorage.getItem(RECENT_KEY) ?? '[]'
    );
    return Array.isArray(stored) ? stored.filter(isHex).slice(0, 10) : [];
  } catch {
    return [];
  }
}

/** Custom colors picked lately (More colors, Eyedropper), newest first. */
const [recentColors, setRecentColors] = createSignal<string[]>(loadRecent());

function rememberColor(hex: string) {
  const next = [hex, ...recentColors().filter((c) => c !== hex)].slice(0, 10);
  setRecentColors(next);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    // Storage may be unavailable (private windows); the session keeps them.
  }
}

export function ColorPicker(props: {
  themeGrid: Swatch[][];
  standard: Swatch[];
  onPick: (value: string | null) => void;
  /** Label of the "no color" choice; omitted when there is none. */
  noneLabel?: string;
  testId?: string;
}) {
  let custom!: HTMLInputElement;
  /** A color from More colors or the Eyedropper (`#rrggbb` or `rgb(…)`). */
  const pickCustom = (css: string) => {
    const hex = toHex(css);
    if (!hex) return;
    rememberColor(hex);
    props.onPick(hex);
  };
  const swatch = (s: Swatch) => (
    <button
      type="button"
      title={s.label}
      aria-label={s.label}
      class="size-4 border border-edge-muted hover:outline hover:outline-2 hover:outline-accent"
      style={{ background: s.css }}
      onClick={() => props.onPick(s.value)}
    />
  );
  return (
    <div class="flex min-w-52 flex-col gap-1.5" data-testid={props.testId}>
      <Show when={props.noneLabel}>
        <PopoverItem
          label={props.noneLabel!}
          icon={
            <span class="block size-3.5 border border-edge bg-[linear-gradient(to_top_right,transparent_45%,red_45%,red_55%,transparent_55%)]" />
          }
          onClick={() => props.onPick(null)}
        />
      </Show>
      <Show when={props.themeGrid.length > 0}>
        <PopoverLabel>Theme colors</PopoverLabel>
        <div class="flex justify-between px-1">
          <For each={props.themeGrid}>
            {(column) => (
              <div class="flex flex-col gap-0.5">
                {swatch(column[0])}
                <div class="mt-1 flex flex-col">
                  <For each={column.slice(1)}>{swatch}</For>
                </div>
              </div>
            )}
          </For>
        </div>
      </Show>
      <PopoverLabel>Standard colors</PopoverLabel>
      <div class="flex justify-between px-1">
        <For each={props.standard}>{swatch}</For>
      </div>
      <Show when={recentColors().length > 0}>
        <PopoverLabel>Recent colors</PopoverLabel>
        <div class="flex gap-[5px] px-1" data-testid="pptx-recent-colors">
          <For each={recentColors()}>
            {(hex) => swatch({ value: hex, css: `#${hex}`, label: `#${hex}` })}
          </For>
        </div>
      </Show>
      <PopoverItem
        label="More colors…"
        icon={
          <span class="block size-3.5 rounded-full bg-[conic-gradient(red,yellow,lime,cyan,blue,magenta,red)]" />
        }
        onClick={() => custom.click()}
      />
      <Show when={eyeDropper()}>
        {(EyeDropper) => (
          <PopoverItem
            label="Eyedropper"
            icon={<Eyedropper class="size-4" />}
            testId="pptx-eyedropper"
            onClick={() => {
              const Ctor = EyeDropper();
              const openEyedropper = async () => {
                try {
                  const { sRGBHex } = await new Ctor().open();
                  pickCustom(sRGBHex);
                } catch {
                  // Escape cancels the pick.
                }
              };
              fireAndForget(openEyedropper(), 'pptx-eyedropper');
            }}
          />
        )}
      </Show>
      <input
        ref={custom}
        type="color"
        class="sr-only"
        tabIndex={-1}
        data-testid="pptx-more-colors"
        onChange={(e) => pickCustom(e.currentTarget.value)}
      />
    </div>
  );
}
