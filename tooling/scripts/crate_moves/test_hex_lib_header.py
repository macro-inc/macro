"""Crate-header trivia must not hide a module or change item attachment."""
import contextlib
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import split_hex_crate as split


class LibHeader(unittest.TestCase):
    @staticmethod
    def fixture_files():
        return {
            'Cargo.toml': '[workspace]\nresolver = "3"\nmembers = [\n  "crates/test/demo",\n  "caller",\n]\n[workspace.dependencies]\ndemo = { path = "crates/test/demo" }\n',
            'crates/test/demo/Cargo.toml': '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2024"\n[features]\ndefault = ["outbound"]\noutbound = []\n',
            'crates/test/demo/src/lib.rs': '//! A documented library.\n// The expansion needs a larger recursion limit.\n#![recursion_limit = "256"]\n#![deny(missing_docs)]\n\npub mod domain;\n#[cfg(feature = "outbound")]\npub mod outbound;\n',
            'crates/test/demo/src/domain.rs': '//! Pure values.\n/// A public value.\npub struct Value;\n',
            'crates/test/demo/src/outbound.rs': '//! Adapter contract example.\n/// Consume a value without changing it.\npub fn value(_: crate::domain::Value) -> u8 { 7 }\n',
            'caller/Cargo.toml': '[package]\nname = "caller"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\ndemo = { workspace = true }\n',
            'caller/src/lib.rs': 'pub fn call() -> u8 { demo::outbound::value(demo::domain::Value) }\n#[test] fn public_api_is_unchanged() { assert_eq!(call(), 7); }\n',
        }

    def test_explanation_before_inner_attributes_preserves_domain(self):
        source = self.fixture_files()['crates/test/demo/src/lib.rs']
        header, items = split.parse_lib(source)
        self.assertEqual(header, [
            '//! A documented library.',
            '// The expansion needs a larger recursion limit.',
            '#![recursion_limit = "256"]',
            '#![deny(missing_docs)]',
        ])
        self.assertEqual([(item.kind, item.name) for item in items], [('mod', 'domain'), ('mod', 'outbound')])
        self.assertEqual(items[0].attrs, [])
        self.assertEqual(items[1].attrs, ['#[cfg(feature = "outbound")]'])
        self.assertEqual(split.gate_of(items[1].attrs), ['outbound'])

    def test_minimal_comment_before_inner_attribute(self):
        header, items = split.parse_lib('//comment\n#![deny(missing_docs)]\npub mod domain;\npub mod outbound;\n')
        self.assertEqual(header, ['//comment', '#![deny(missing_docs)]'])
        self.assertEqual([(item.kind, item.name) for item in items], [('mod', 'domain'), ('mod', 'outbound')])

    def test_multiline_attributes_and_repeated_comment_groups(self):
        source = '''//! Library docs.
// First crate policy.

#![cfg_attr(
    feature = "strict",
    deny(missing_docs)
)]
// Second crate policy.
//! More crate docs.
#![recursion_limit = "256"]

// Domain explanation.
/// Domain documentation.
#[cfg(feature = "domain")]
pub mod domain;
'''
        header, items = split.parse_lib(source)
        self.assertEqual('\n'.join(header), source.split('\n\n// Domain explanation.')[0])
        self.assertEqual(len(items), 1)
        self.assertEqual((items[0].kind, items[0].name), ('mod', 'domain'))
        self.assertEqual(items[0].attrs, ['// Domain explanation.', '/// Domain documentation.', '#[cfg(feature = "domain")]'])
        self.assertEqual(split.gate_of(items[0].attrs), ['domain'])

    def test_comments_outer_docs_and_attributes_stay_with_items(self):
        source = '''//! Crate docs.
#![deny(missing_docs)]

// This explains the next module, not the crate.

/// A domain.
#[cfg(feature = "domain")]
pub mod domain;
// An adapter.
#[cfg(feature = "outbound")]
pub mod outbound;
'''
        header, items = split.parse_lib(source)
        self.assertEqual(header, ['//! Crate docs.', '#![deny(missing_docs)]'])
        self.assertEqual([(item.kind, item.name) for item in items], [('mod', 'domain'), ('mod', 'outbound')])
        self.assertEqual(items[0].attrs, ['// This explains the next module, not the crate.', '/// A domain.', '#[cfg(feature = "domain")]'])
        self.assertEqual(items[1].attrs, ['// An adapter.', '#[cfg(feature = "outbound")]'])


class GeneratedHeaders(unittest.TestCase):
    def generated(self, module, header):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            files = LibHeader.fixture_files()
            path = 'crates/test/demo/src/lib.rs'
            files[path] = header + 'pub mod domain;\n#[cfg(feature = "outbound")]\npub mod outbound;\n'
            for path, text in files.items():
                target = root / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(text)
            subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
            subprocess.run(['git', 'add', '.'], cwd=root, check=True)
            subprocess.run(['git', '-c', 'user.name=Agent', '-c', 'user.email=agent@example.com', 'commit', '-qm', 'fixture'], cwd=root, check=True)
            original_run = module.run

            def run(*args, **kwargs):
                if args[0] == 'rustfmt':
                    return None
                return original_run(*args, **kwargs)

            previous = os.getcwd()
            try:
                os.chdir(root)
                with patch.object(module, 'ROOT', str(root)), patch.object(module, 'SPLITS', str(root / 'tooling/scripts/crate_moves/hex_splits')), patch.object(module, 'run', side_effect=run), patch.object(sys, 'argv', ['split_hex_crate.py', '--no-fixup', 'crates/test/demo']), contextlib.redirect_stdout(io.StringIO()):
                    module.main()
            finally:
                os.chdir(previous)
            return {str(p.relative_to(root)): p.read_bytes() for p in root.rglob('*') if p.is_file() and '.git' not in p.parts}

    def test_new_explanatory_header_emits_complete_attributes_in_every_lib(self):
        preamble = '// Expansion policy.\n#![recursion_limit = "256"]\n\n// Documentation policy.\n#![cfg_attr(\n    feature = "strict",\n    deny(missing_docs)\n)]\n#![deny(missing_docs)]\n'
        output = self.generated(split, '//! Library docs.\n' + preamble + '\n')
        for path in ('src/lib.rs', 'core/src/lib.rs', 'outbound/src/lib.rs'):
            with self.subTest(path=path):
                text = output['crates/test/demo/' + path].decode()
                self.assertTrue(text.startswith(preamble), text)
                self.assertIn('//!', text[len(preamble):])



if __name__ == '__main__':
    unittest.main()
