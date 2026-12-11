"""Exercise the tooltip similarity check against a temporary Git working tree."""

import contextlib
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "checks" / "python"))

import tooltip_similarity  # noqa: E402


class TooltipSimilarityTest(unittest.TestCase):
    def setUp(self) -> None:
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        subprocess.run(["git", "init", "--quiet"], cwd=self.root, check=True)

    def write_tracked(self, path: str, content: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(content, encoding="utf-8")
        subprocess.run(["git", "add", "--", path], cwd=self.root, check=True)

    def run_check(
        self, baseline: dict[str, int], argv: list[str] | None = None
    ) -> tuple[int, str]:
        output = io.StringIO()
        with (
            contextlib.chdir(self.root),
            contextlib.redirect_stdout(output),
            mock.patch.object(tooltip_similarity, "BASELINE", baseline),
        ):
            code = tooltip_similarity.main([] if argv is None else argv)
        return code, output.getvalue()

    def test_exact_duplicate_tooltips_are_flagged(self) -> None:
        self.write_tracked(
            "apps/web/src/Dup.tsx",
            """\
export function Dup() {
  return (
    <div>
      <Tooltip label="Save">Save</Tooltip>
      <Tooltip content="Share"><span>Share</span></Tooltip>
      <Tooltip text="Archive">Archive</Tooltip>
      <SimpleTooltip label="Duplicate">Duplicate</SimpleTooltip>
      <Button tooltip="Delete">Delete</Button>
      <Button tooltip={{ content: 'Clear Draft' }}>Clear Draft</Button>
      <button title="Split cell">Split cell</button>
      <Tooltip.Root>
        <Tooltip.Trigger>Refresh</Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content>Refresh</Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
      <KTooltip>
        <KTooltip.Trigger>Pin</KTooltip.Trigger>
        <KTooltip.Portal>
          <KTooltip.Content>Pin</KTooltip.Content>
        </KTooltip.Portal>
      </KTooltip>
      <KobalteTooltip>
        <KobalteTooltip.Trigger>Mute</KobalteTooltip.Trigger>
        <KobalteTooltip.Portal>
          <KobalteTooltip.Content>Mute</KobalteTooltip.Content>
        </KobalteTooltip.Portal>
      </KobalteTooltip>
      <HeaderActionButton label="Ask Macro" tooltip="Ask Macro" icon={<SparkleIcon />} />
    </div>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn(
            "apps/web/src/Dup.tsx: redundant tooltip count is 11 (+11 vs baseline of 0)",
            output,
        )
        for line, text in [
            (4, "Save"),
            (5, "Share"),
            (6, "Archive"),
            (7, "Duplicate"),
            (8, "Delete"),
            (9, "Clear Draft"),
            (10, "Split cell"),
            (11, "Refresh"),
            (17, "Pin"),
            (23, "Mute"),
            (29, "Ask Macro"),
        ]:
            self.assertIn(
                f"apps/web/src/Dup.tsx:{line}: tooltip {text!r} is 100% similar", output
            )

    def test_high_similarity_above_70_percent_is_flagged(self) -> None:
        self.write_tracked(
            "apps/web/src/Similar.tsx",
            """\
export function Similar() {
  return (
    <>
      <Button tooltip="Delete items">Delete item</Button>
      <Tooltip label="  SAVE... ">save!</Tooltip>
      <Button tooltip="Delete item(s)">Delete item</Button>
      <Button tooltip="Delete (delete)">Delete item</Button>
      <Button tooltip="Open (tab)">Open tab</Button>
      <Button tooltip="Add (space)">Add space</Button>
    </>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn("apps/web/src/Similar.tsx:4:", output)
        self.assertIn("95.7%", output)
        self.assertIn("apps/web/src/Similar.tsx:5:", output)
        self.assertIn("100%", output)
        # Plural "(s)" and lowercase prose parentheticals must NOT be exempted as shortcuts.
        self.assertIn("apps/web/src/Similar.tsx:6:", output)
        self.assertIn("apps/web/src/Similar.tsx:7:", output)
        self.assertIn("apps/web/src/Similar.tsx:8:", output)
        self.assertIn("apps/web/src/Similar.tsx:9:", output)

    def test_informative_tooltips_at_or_below_70_percent_are_allowed(self) -> None:
        # Verify exact 70% boundary: "abcdefg" (7) vs "abcdefghijxxx" (13) -> 14/20 = 0.70
        self.assertAlmostEqual(
            tooltip_similarity.text_similarity("abcdefg", "abcdefghijxxx"), 0.70
        )
        self.write_tracked(
            "apps/web/src/Good.tsx",
            """\
export function Good() {
  return (
    <>
      <Button tooltip="Save changes to cloud storage and notify collaborators">
        Save
      </Button>
      <Tooltip label="Written by Macro after the call">Summary</Tooltip>
      <button title="abcdefghijxxx">abcdefg</button>
    </>
  );
}
""",
        )
        self.assertEqual(self.run_check({}), (0, ""))

    def test_icon_only_controls_are_always_allowed(self) -> None:
        self.write_tracked(
            "apps/web/src/Icons.tsx",
            """\
import Sparkle from '@icon/system/regular/sparkle.svg';
import { Trash } from '@icon/lucide';

export function Icons(props: { size?: string }) {
  return (
    <>
      <Button tooltip="Close" aria-label="Close">
        <XIcon class="size-4" />
      </Button>
      <Button tooltip="Ask Macro">
        <Sparkle class="size-4" />
      </Button>
      <Tooltip label="Delete">
        <Trash />
      </Tooltip>
      <button title="Close">
        <svg viewBox="0 0 16 16"><title>Close</title><path d="M0 0" /></svg>
      </button>
      <Button tooltip="Close">
        <XIcon />
        <span class="sr-only">Close</span>
      </Button>
      <HeaderActionButton
        size="icon-md"
        label="Create task"
        tooltip="Create task"
        icon={<TaskIcon />}
      />
      <HeaderActionButton
        size={props.size}
        label="Ask Macro"
        tooltip="Ask Macro"
        icon={<AgentIcon />}
      />
    </>
  );
}
""",
        )
        self.assertEqual(self.run_check({}), (0, ""))

    def test_unrelated_dynamic_text_and_non_html_title_props_are_allowed(self) -> None:
        self.write_tracked(
            "apps/web/src/Dynamic.tsx",
            """\
export function Dynamic(props: { item: { name: string }; other: { label: string } }) {
  return (
    <>
      <span title={props.item.name}>{props.other.label}</span>
      <Button tooltip="Delete">{getLabel()}</Button>
      <Button tooltip="Delete">{/* a */ getLabel() /* b */}</Button>
      <Button tooltip={`Delete ${props.item.name}`}>Delete</Button>
      <Button tooltip="Expand">
        <Show when={open()}>Expand</Show>
      </Button>
      <Dialog title="Settings">Settings</Dialog>
      <Card title="Overview">Overview</Card>
    </>
  );
}
""",
        )
        self.assertEqual(self.run_check({}), (0, ""))

    def test_dynamic_tooltips_repeating_their_trigger_are_flagged(self) -> None:
        self.write_tracked(
            "apps/web/src/DynamicRepeat.tsx",
            """\
export function DynamicRepeat(props: { label: string; iconOnly?: boolean }) {
  return (
    <>
      <Tooltip label={props.label} class="min-w-0"><span>{props.label}</span></Tooltip>
      <span title={item.name} class="truncate">{item.name}</span>
      <Button tooltip={label()}><DownloadIcon /><Show when={!props.iconOnly}>{label()}</Show></Button>
      <Button tooltip={{ content: name(), placement: 'top' }}>{name()} ({count()})</Button>
      <HeaderActionButton label={props.label} tooltip={props.label} icon={<SparkleIcon />} />
      <Tooltip.Root>
        <Tooltip.Trigger>{title()}</Tooltip.Trigger>
        <Tooltip.Content>{ title() }</Tooltip.Content>
      </Tooltip.Root>
      <Tooltip label={`Denied by ${outcome().by}`}><span>Denied by <b>{outcome().by}</b></span></Tooltip>
      <Button tooltip="Items">{count()} items</Button>
      <Button tooltip={props.label}><TruncatedText text={props.label} /></Button>
      <Button tooltip={props.label}><TruncatedCellText text={props.label} /></Button>
      <button title={props.label}><FileIcon /><span class="hidden sm:inline">{props.label}</span></button>
      <button title={props.label}><FileIcon /><span class="hidden not-touch:inline">{props.label}</span></button>
    </>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        for line in (4, 5, 6, 7, 8, 9, 13, 14, 15, 16, 17, 18):
            self.assertIn(f"apps/web/src/DynamicRepeat.tsx:{line}:", output)
        self.assertIn(
            "tooltip {props.label} repeats text its trigger already renders",
            output,
        )

    def test_dynamic_tooltips_adding_information_are_allowed(self) -> None:
        self.write_tracked(
            "apps/web/src/DynamicInfo.tsx",
            """\
export function DynamicInfo(props: { url: string; when: string; details?: string }) {
  let el!: HTMLSpanElement;
  return (
    <>
      <Tooltip label={formatFullDate(ts())}><span>{formatShortDate(ts())}</span></Tooltip>
      <Button tooltip={`Preview ${props.schedule.name}`}>Preview</Button>
      <Button tooltip={t('settings.copyLink', { name: current().name })}>Copy link</Button>
      <span title={props.url}>{title()}</span>
      <Tooltip label={name()} measureTarget={() => el}><span ref={el} class="truncate">{name()}</span></Tooltip>
      <Tooltip.Root measureTarget={() => el}>
        <Tooltip.Trigger ref={el} class="truncate">{name()}</Tooltip.Trigger>
        <Tooltip.Content>{name()}</Tooltip.Content>
      </Tooltip.Root>
      <Tooltip label={props.details ?? props.when}><span>{props.when}</span></Tooltip>
      <Button tooltip={tooltip()}>{label()}</Button>
      <Button tooltip={{ content: label(), hotkey: TOKENS.save }}>{label()}</Button>
      <Button tooltip={{ content: label(), disabled: true }}>{label()}</Button>
      <Button tooltip={{ content: label(), measureTarget: () => el }}><span ref={el} class="truncate">{label()}</span></Button>
      <ViewBreadcrumbs.Button tooltip={name()}>{name()}</ViewBreadcrumbs.Button>
      <button title={props.details}><span>{props.when}</span><span class="hidden touch:block">{props.details}</span></button>
      <Button tooltip={props.details}><TruncatedText text={props.when} /></Button>
    </>
  );
}
""",
        )
        self.assertEqual(self.run_check({}), (0, ""))

    def test_truncating_tooltip_triggers_need_measure_target(self) -> None:
        # Line 7 adds detail, yet is flagged: the check cannot tell it from the
        # cut-off text built another way, so its remedy is a child that truncates.
        self.write_tracked(
            "apps/web/src/Truncating.tsx",
            """\
export function Truncating(props: { label: string; wrap?: boolean }) {
  let el!: HTMLSpanElement;
  return (
    <>
      <Tooltip label={props.label} class="min-w-0 truncate" as="span"><span>{actor()} {props.verb}</span></Tooltip>
      <Tooltip label={props.label} class={cn('min-w-0', !props.wrap && 'truncate')}><span>{props.verb}</span></Tooltip>
      <Tooltip.Root>
        <Tooltip.Trigger class="block truncate">{summary()}</Tooltip.Trigger>
        <Tooltip.Content>{details()}</Tooltip.Content>
      </Tooltip.Root>
      <Tooltip label={props.label} class="min-w-0 truncate" measureTarget={() => el}><span ref={el}>{props.verb}</span></Tooltip>
      <Tooltip label="Edit queued message" class="flex w-full min-w-0"><button class="truncate">{preview()}</button></Tooltip>
      <Tooltip label={props.label} class="max-w-full truncate" disabled><span>{props.verb}</span></Tooltip>
      <Tooltip label="Open the call" class="min-w-0 truncate"><span>{props.verb}</span></Tooltip>
    </>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        for line in (5, 6, 7):
            self.assertIn(
                f"apps/web/src/Truncating.tsx:{line}: <", output
            )
        self.assertIn("without measureTarget", output)
        for line in (11, 12, 13, 14):
            self.assertNotIn(f"apps/web/src/Truncating.tsx:{line}:", output)

    def test_keyboard_shortcut_and_sibling_props(self) -> None:
        self.write_tracked(
            "apps/web/src/Shortcuts.tsx",
            """\
export function Shortcuts() {
  return (
    <>
      <Tooltip content="Search" shortcut="⌘K">Search</Tooltip>
      <Tooltip label="Search" hotkey={TOKENS.search}>Search</Tooltip>
      <Button tooltip={{ content: 'Save', shortcut: 'Mod+S' }}>Save</Button>
      <Button tooltip={{ content: 'Search', hotkey: TOKENS.search }}>Search</Button>
      <Button tooltip="Search" shortcut="⌘K">Search</Button>
      <Button tooltip="Search" hotkey={TOKENS.search}>Search</Button>
      <Button tooltip="Search" tooltipDisabled>Search</Button>
      <Button tooltip="Search" tooltipDisabled={true}>Search</Button>
      <HeaderActionButton label="Search" tooltip="Search" shortcut="⌘K" icon={<SearchIcon />} />
      <Tooltip.Root>
        <Tooltip.Trigger>Search</Tooltip.Trigger>
        <Tooltip.Content>
          Search <Hotkey token={TOKENS.search} />
        </Tooltip.Content>
      </Tooltip.Root>
      <Tooltip content="Save (⌘S)">Save</Tooltip>
      <Button tooltip="Search (⌘K)">Search</Button>
      <Button tooltip="See all slides (G)">All slides</Button>
    </>
  );
}
""",
        )
        self.assertEqual(self.run_check({}), (0, ""))

        # If the visible text ALREADY contains the shortcut, it's redundant again.
        self.write_tracked(
            "apps/web/src/RedundantShortcut.tsx",
            '<Button tooltip="Search (⌘K)">Search (⌘K)</Button>\n',
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn("apps/web/src/RedundantShortcut.tsx:1:", output)

    def test_overflow_self_gating_and_disabled_tooltips_are_allowed(self) -> None:
        self.write_tracked(
            "apps/web/src/Gated.tsx",
            """\
export function Gated() {
  let el!: HTMLSpanElement;
  return (
    <>
      <Tooltip label="Long title" measureTarget={() => el}>Long title</Tooltip>
      <Tooltip.Root measureTarget={() => el}>
        <Tooltip.Trigger>Long title</Tooltip.Trigger>
        <Tooltip.Content>Long title</Tooltip.Content>
      </Tooltip.Root>
      <ViewBreadcrumbs.Button tooltip="Calls">Calls</ViewBreadcrumbs.Button>
      <ViewBreadcrumbs.ReturnButton tooltip="Routines">Routines</ViewBreadcrumbs.ReturnButton>
      <RibbonTextButton tooltip="Move Earlier">Move Earlier</RibbonTextButton>
      <Button tooltip={{ content: 'Create', disabled: true }}>Create</Button>
      <Button tooltip={{ content: 'Create', measureTarget: () => el }}>Create</Button>
      <Tooltip label="Create" disabled>Create</Tooltip>
      <Tooltip label="Create" disabled={true}>Create</Tooltip>
    </>
  );
}
""",
        )
        self.assertEqual(self.run_check({}), (0, ""))

    def test_localized_ts_and_json_strings(self) -> None:
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en.ts",
            """\
import common from './en/common';
import tabs from './en/tabs';
export default {
  common, // inline comment must not drop the next entry
  tabs,
};
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en/common.ts",
            """\
export default {
  goToToday: 'Go To Today',
  save: 'Save',
  saveHelp: 'Save changes to cloud storage and notify collaborators',
  editSubject: 'Edit {{subject}}',
};
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en/tabs.ts",
            """\
export default {
  'record-overview': 'Record overview',
};
""",
        )
        self.write_tracked(
            "apps/web/src/Localized.tsx",
            """\
export function Localized(props: { name: string }) {
  return (
    <>
      <Button tooltip={t('common.goToToday')}>{t('common.goToToday')}</Button>
      <Button tooltip={t('common.goToToday')}>Go To Today</Button>
      <Button tooltip={t('common.saveHelp')}>{t('common.save')}</Button>
      <Button tooltip={t('common.editSubject', { subject: 'task' })}>Edit task</Button>
      <Button tooltip={t('common.editSubject', { subject: props.name })}>Edit task</Button>
      <Button tooltip={t('common.save', { a: 1 }) || other({ b: 2 })}>Save</Button>
      <Button tooltip={t('tabs.record-overview')}>Record overview</Button>
    </>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn(
            "apps/web/src/Localized.tsx: redundant tooltip count is 4 (+4 vs baseline of 0)",
            output,
        )
        self.assertIn("apps/web/src/Localized.tsx:4:", output)
        self.assertIn("apps/web/src/Localized.tsx:5:", output)
        self.assertIn("apps/web/src/Localized.tsx:7:", output)
        self.assertIn("apps/web/src/Localized.tsx:10:", output)
        self.assertNotIn("apps/web/src/Localized.tsx:6:", output)
        self.assertNotIn("apps/web/src/Localized.tsx:8:", output)
        # Dynamic `|| other(...)` fallback must NOT be falsely resolved as static `t()`.
        self.assertNotIn("apps/web/src/Localized.tsx:9:", output)

    def test_localized_json_fallback(self) -> None:
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en.json",
            '{"nav": {"settings": "Settings", "help": "Open settings panel"}}\n',
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/fr.json",
            '{"nav": {"settings": "Paramètres", "help": "Paramètres…"}}\n',
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/ar.json",
            '{"nav": {"settings": "الإعدادات", "help": "الإعدادات؟"}}\n',
        )
        # Metadata file must be ignored by locale loader.
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/translated-from.json",
            '{"nav": {"settings": "deadbeef", "help": "deadbeef"}}\n',
        )
        self.write_tracked(
            "apps/web/src/JsonLoc.tsx",
            "<Button tooltip={t('nav.help')}>{t('nav.settings')}</Button>\n",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        # Deduplicated to 1 violation for the JSX site even though both ar and fr fail.
        self.assertIn(
            "apps/web/src/JsonLoc.tsx: redundant tooltip count is 1 (+1 vs baseline of 0)",
            output,
        )
        self.assertIn("ar: 100%", output)
        self.assertIn("fr: 100%", output)
        self.assertNotIn("en:", output)
        self.assertNotIn("translated-from", output)

    def test_multilingual_ts_locales_dedup_and_non_english_only_violation(self) -> None:
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en.ts",
            """\
import common from './en/common';
export default { common };
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en/common.ts",
            """\
export default {
  save: 'Save',
  saveTip: 'Save changes to cloud storage',
  today: 'Today',
  goToToday: 'Today',
  back: 'Back',
  backEsc: 'Back (Esc)',
};
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/de.ts",
            """\
export default {
  common: {
    save: 'Speichern',
    saveTip: 'Speichern!',
    today: 'Heute',
    goToToday: 'Heutige',
    back: 'Zurück',
    backEsc: 'Zurück (Strg+Z)',
  },
};
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/fr.ts",
            """\
export default {
  common: {
    save: 'Enregistrer',
    saveTip: 'Enregistrer les modifications dans le cloud',
    today: 'Aujourd’hui',
    goToToday: '« Aujourd’hui… »',
    back: 'Retour',
    backEsc: 'Retour (Échap)',
  },
};
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/ja.ts",
            """\
export default {
  common: {
    save: '保存',
    saveTip: 'クラウドに変更を保存して共有します',
    today: '今日',
    goToToday: '「今日。」',
    back: '戻る',
    backEsc: '戻る（Esc）',
  },
};
""",
        )
        self.write_tracked(
            "apps/web/src/MultiLocale.tsx",
            """\
export function MultiLocale() {
  return (
    <>
      <Button tooltip={t('common.saveTip')}>{t('common.save')}</Button>
      <Button tooltip={t('common.goToToday')}>{t('common.today')}</Button>
      <Button tooltip={t('common.backEsc')}>{t('common.back')}</Button>
    </>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        # Line 4 fails ONLY in German (passes in en/fr/ja); line 5 fails across all 4 locales
        # but deduplicates to 1 finding; line 6 is exempted in all locales (Esc, Strg+Z, Échap, （Esc）).
        self.assertIn(
            "apps/web/src/MultiLocale.tsx: redundant tooltip count is 2 (+2 vs baseline of 0)",
            output,
        )
        self.assertIn("apps/web/src/MultiLocale.tsx:4:", output)
        self.assertIn("locales: de: 100%", output)
        self.assertIn("apps/web/src/MultiLocale.tsx:5:", output)
        self.assertIn("en: 100%", output)
        self.assertIn("fr: 100%", output)
        self.assertIn("ja: 100%", output)
        self.assertIn("de: 83.3%", output)
        self.assertNotIn("apps/web/src/MultiLocale.tsx:6:", output)

    def test_unicode_normalization_across_scripts(self) -> None:
        self.write_tracked(
            "apps/web/src/Unicode.tsx",
            """\
export function Unicode() {
  return (
    <>
      <Button tooltip="STRASSE">Straße</Button>
      <Button tooltip="« Enregistrer… »">enregistrer</Button>
      <Button tooltip="削除。">「削除」</Button>
      <Button tooltip="Ｓａｖｅ　">save</Button>
      <Button tooltip="сохранить">Сохранить!</Button>
      <Button tooltip="حفظ؟">حفظ</Button>
      <Button tooltip="戻る（Esc）">戻る</Button>
      <Button tooltip="クラウドに変更を保存する">保存</Button>
    </>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn(
            "apps/web/src/Unicode.tsx: redundant tooltip count is 6 (+6 vs baseline of 0)",
            output,
        )
        for line in (4, 5, 6, 7, 8, 9):
            self.assertIn(f"apps/web/src/Unicode.tsx:{line}:", output)
        # Fullwidth CJK shortcut and genuinely informative CJK tooltip are allowed.
        self.assertNotIn("apps/web/src/Unicode.tsx:10:", output)
        self.assertNotIn("apps/web/src/Unicode.tsx:11:", output)

    def test_unrelated_t_calls_and_locale_header_comments_do_not_interfere(self) -> None:
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en.ts",
            """\
// Header comment mentioning export default before imports
import common from './en/common';
export default { common };
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/en/common.ts",
            """\
// Comment mentioning export default { fake: 'x' }
export default {
  goToToday: 'Go To Today',
  $special: 'Special',
};
""",
        )
        self.write_tracked(
            "apps/web/src/lib/i18n/locales/fr.ts",
            """\
// Comment mentioning export default before import type { PartialDictionary }
import type { PartialDictionary } from '../dictionary';
export default {
  common: {
    goToToday: 'Aujourd’hui',
    $special: 'Spécial',
  },
};
""",
        )
        self.write_tracked(
            "apps/web/src/StaticWithUnrelatedT.tsx",
            """\
export function StaticWithUnrelatedT(props: { obj: { t: (k: string) => void } }) {
  return (
    <>
      <Button tooltip="Save">{/* previously t('old.deletedKey') */}Save</Button>
      <Button tooltip="Save"><span onClick={() => log(t('old.deletedKey'))}>Save</span></Button>
      <Button tooltip="can't('save')">can't('save')</Button>
      <Button tooltip="Save"><span onClick={() => props.obj.t('unknown')}>Save</span></Button>
      <Button tooltip="Save"><span class="sr-only">{t('common.goToToday')}</span>Save</Button>
      <Button tooltip={t('common.$special')}>{t('common.$special')}</Button>
      <Button tooltip="すべて表示（G）">すべて表示</Button>
    </>
  );
}
""",
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn(
            "apps/web/src/StaticWithUnrelatedT.tsx: redundant tooltip count is 6 (+6 vs baseline of 0)",
            output,
        )
        # Lines 4-8 are pure static literals: must be flagged WITHOUT bogus locale attribution.
        for line in (4, 5, 6, 7, 8):
            matching = [ln for ln in output.splitlines() if f"StaticWithUnrelatedT.tsx:{line}:" in ln]
            self.assertEqual(len(matching), 1, f"Expected finding on line {line}: {output}")
            self.assertNotIn("locales:", matching[0])
        # Line 9 resolves `$special` across both en and fr despite header comments mentioning `export default`.
        line9 = [ln for ln in output.splitlines() if "StaticWithUnrelatedT.tsx:9:" in ln]
        self.assertEqual(len(line9), 1)
        self.assertIn("en: 100%", line9[0])
        self.assertIn("fr: 100%", line9[0])
        # Line 10 has fullwidth CJK single-key shortcut `（G）`: allowed.
        self.assertNotIn("StaticWithUnrelatedT.tsx:10:", output)
        # Near-70% threshold formatting must never print "70% (> 70%)".
        self.assertEqual(tooltip_similarity.format_pct(0.7001), "70.01%")

    def test_comments_strings_templates_and_complex_jsx_parsing(self) -> None:
        self.write_tracked(
            "apps/web/src/Edge.tsx",
            """\
// Note: glob aliases like @design/* or @icon/* must not blind the rest of the file.
const glob = "/*";
const html = '<button title="Save">Save</button>';
const snippet = `<Tooltip label="Save">Save</Tooltip>`;
const css = `
/* multi-line template comment must not blind the rest of the file
`;
const re = /foo'bar/;

export function Edge(props: { x: number; cond: boolean }) {
  // <Button tooltip="Commented">Commented</Button>
  const ignored = <p>Don't</p>; // <Button tooltip="AfterApostrophe">AfterApostrophe</Button>
  return (
    <>
      <>
        {props.cond && <p>Don't break balanced braces</p>}
      </>
      {/* <Button tooltip="JsxCommented">JsxCommented</Button> */}
      <Button
        onClick={() => props.x > 0 && doThing()}
        tooltip={{ 'data-k': 1, [props.x]: 2, content: 'Save' }}
      >
        <span data-a="foo {bar" data-b="</Button>">Save</span>
      </Button>
      <Tooltip.Root>
        {/* <Tooltip.Content>Unrelated</Tooltip.Content> */}
        <Tooltip.Trigger>Reload</Tooltip.Trigger>
        <Tooltip.Portal>
          <Tooltip.Content>Reload</Tooltip.Content>
        </Tooltip.Portal>
      </Tooltip.Root>
    </>
  );
}
""",
        )
        # Untracked file must be ignored.
        (self.root / "apps/web/src/Untracked.tsx").write_text(
            '<Button tooltip="Save">Save</Button>\n', encoding="utf-8"
        )
        code, output = self.run_check({})
        self.assertEqual(code, 1)
        self.assertIn(
            "apps/web/src/Edge.tsx: redundant tooltip count is 2 (+2 vs baseline of 0)",
            output,
        )
        self.assertIn("apps/web/src/Edge.tsx:19:", output)
        self.assertIn("apps/web/src/Edge.tsx:25:", output)
        for forbidden in ("Commented", "AfterApostrophe", "JsxCommented", "Untracked"):
            self.assertNotIn(forbidden, output)

    def test_list_cli_mode_prints_findings_and_exits_zero(self) -> None:
        path = "apps/web/src/Listed.tsx"
        self.write_tracked(path, '<Button tooltip="Save">Save</Button>\n')
        code, output = self.run_check({path: 1}, argv=["--list"])
        self.assertEqual(code, 0)
        self.assertIn(f"{path}:1: tooltip 'Save' is 100% similar to visible text 'Save'", output)

    def test_baseline_ratchet(self) -> None:
        path = "apps/web/src/Legacy.tsx"
        self.write_tracked(path, '<Button tooltip="Save">Save</Button>\n')

        # Exact baseline passes.
        self.assertEqual(self.run_check({path: 1}), (0, ""))

        # Unstaged edit adding a second violation fails.
        (self.root / path).write_text(
            '<Button tooltip="Save">Save</Button>\n'
            '<Button tooltip="Cancel">Cancel</Button>\n',
            encoding="utf-8",
        )
        code, output = self.run_check({path: 1})
        self.assertEqual(code, 1)
        self.assertIn(
            f"{path}: redundant tooltip count is 2 (+1 vs baseline of 1)", output
        )
        self.assertIn(f"{path}:1:", output)
        self.assertIn(f"{path}:2:", output)

        # Lowering count below baseline requires lowering baseline.
        (self.root / path).write_text(
            '<Button tooltip="Save">Save</Button>\n', encoding="utf-8"
        )
        code, output = self.run_check({path: 2})
        self.assertEqual(code, 1)
        self.assertIn(
            f"{path}: stale redundant tooltip baseline of 2; lower it to 1", output
        )

        # Removing all violations requires removing baseline entry.
        (self.root / path).write_text("<Button>Save</Button>\n", encoding="utf-8")
        code, output = self.run_check({path: 1})
        self.assertEqual(code, 1)
        self.assertIn(
            f"{path}: stale redundant tooltip baseline of 1; remove it", output
        )
        self.assertEqual(self.run_check({}), (0, ""))


if __name__ == "__main__":
    unittest.main()
