#!/usr/bin/env python3
"""Tests for publish_runtime_bootstrap.py, run as a CLI like the workflow does."""

from __future__ import annotations

import base64
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

SCRIPT = Path(__file__).resolve().parent / 'publish_runtime_bootstrap.py'
BASE = 'https://github.com/HumaLab/EntropIA-Pro-Lite/releases/download/runtime-bootstrap'


def raw_private_b64(key: Ed25519PrivateKey) -> str:
    raw = key.private_bytes(
        serialization.Encoding.Raw,
        serialization.PrivateFormat.Raw,
        serialization.NoEncryption(),
    )
    return base64.standard_b64encode(raw).decode('ascii')


def payload(entry: dict) -> bytes:
    text = '\n'.join(
        [
            entry['app_version'],
            entry['platform'],
            entry['pack_version'],
            entry['archive_url'],
            entry['archive_sha256'],
            str(entry['archive_size']),
        ]
    )
    for url in entry.get('additional_part_urls', []):
        text += '\n' + url
    return text.encode('utf-8')


class PublishRuntimeBootstrapTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.key = Ed25519PrivateKey.generate()
        self.index = self.dir / 'manifest.json'

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def run_script(self, *args: str, key: Ed25519PrivateKey | None = None) -> subprocess.CompletedProcess:
        return subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                '--private-key-b64',
                raw_private_b64(key or self.key),
                *args,
            ],
            capture_output=True,
            text=True,
            check=False,
        )

    def publish_source(self, key: Ed25519PrivateKey | None = None) -> None:
        result = self.run_script(
            '--app-version', '1.9.1',
            '--platform', 'windows-x86_64',
            '--pack-version', '2026.11.10',
            '--archive-url', f'{BASE}/runtime-pack-windows-x86_64-2026.11.10.zip.part000',
            '--additional-part-url', f'{BASE}/runtime-pack-windows-x86_64-2026.11.10.zip.part001',
            '--archive-sha256', 'ab' * 32,
            '--archive-size', '2451026940',
            '--output', str(self.index),
            key=key,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def reuse(self, *extra: str) -> subprocess.CompletedProcess:
        return self.run_script(
            '--app-version', '1.9.2',
            '--platform', 'windows-x86_64',
            '--pack-version', '2026.11.10',
            '--reuse-from-app-version', '1.9.1',
            '--merge-into', str(self.index),
            '--output', str(self.index),
            *extra,
        )

    def releases(self) -> list[dict]:
        return json.loads(self.index.read_text(encoding='utf-8'))['releases']

    def test_reuse_signs_the_existing_parts_for_the_new_app_version(self) -> None:
        self.publish_source()
        result = self.reuse()
        self.assertEqual(result.returncode, 0, result.stderr)

        source, reused = self.releases()
        self.assertEqual(source['app_version'], '1.9.1')
        self.assertEqual(reused['app_version'], '1.9.2')
        for field in ('platform', 'pack_version', 'archive_url', 'additional_part_urls', 'archive_sha256', 'archive_size'):
            self.assertEqual(reused[field], source[field], field)
        public: Ed25519PublicKey = self.key.public_key()
        public.verify(base64.standard_b64decode(reused['signature']), payload(reused))
        self.assertIn('archive_sha256=' + 'ab' * 32, result.stdout)

    def test_reuse_refuses_when_the_source_entry_is_missing(self) -> None:
        self.publish_source()
        result = self.run_script(
            '--app-version', '1.9.2',
            '--platform', 'linux-x86_64',
            '--pack-version', '2026.11.10',
            '--reuse-from-app-version', '1.9.1',
            '--merge-into', str(self.index),
            '--output', str(self.index),
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('no entry for app_version 1.9.1 platform linux-x86_64', result.stderr)
        self.assertEqual([r['app_version'] for r in self.releases()], ['1.9.1'])

    def test_reuse_refuses_a_different_pack_version(self) -> None:
        self.publish_source()
        result = self.run_script(
            '--app-version', '1.9.2',
            '--platform', 'windows-x86_64',
            '--pack-version', '2026.12.0',
            '--reuse-from-app-version', '1.9.1',
            '--merge-into', str(self.index),
            '--output', str(self.index),
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('pack_version 2026.11.10, not 2026.12.0', result.stderr)
        self.assertEqual(len(self.releases()), 1)

    def test_reuse_refuses_a_source_entry_this_key_did_not_sign(self) -> None:
        self.publish_source(key=Ed25519PrivateKey.generate())
        result = self.reuse()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('signature does not verify', result.stderr)
        self.assertEqual(len(self.releases()), 1)

    def test_reuse_cannot_be_combined_with_archive_inputs(self) -> None:
        self.publish_source()
        result = self.reuse('--archive-sha256', 'cd' * 32, '--archive-size', '1')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('--reuse-from-app-version takes the archive from the source entry', result.stderr)

    def test_reuse_needs_an_existing_index(self) -> None:
        result = self.reuse()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('--reuse-from-app-version needs --merge-into', result.stderr)

    def test_list_parts_prints_the_asset_names_of_the_entry(self) -> None:
        self.publish_source()
        self.assertEqual(self.reuse().returncode, 0)
        listed = subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                '--list-parts', str(self.index),
                '--app-version', '1.9.2',
                '--platform', 'windows-x86_64',
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(listed.returncode, 0, listed.stderr)
        self.assertEqual(
            listed.stdout.split(),
            [
                'runtime-pack-windows-x86_64-2026.11.10.zip.part000',
                'runtime-pack-windows-x86_64-2026.11.10.zip.part001',
            ],
        )

    def test_list_parts_fails_without_a_matching_entry(self) -> None:
        self.publish_source()
        listed = subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                '--list-parts', str(self.index),
                '--app-version', '1.9.2',
                '--platform', 'windows-x86_64',
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(listed.returncode, 0)
        self.assertEqual(listed.stdout, '')

    def test_archive_sha256_mode_still_requires_archive_url(self) -> None:
        result = self.run_script(
            '--app-version', '1.9.2',
            '--platform', 'windows-x86_64',
            '--pack-version', '2026.11.10',
            '--archive-sha256', 'ab' * 32,
            '--archive-size', '1',
            '--output', str(self.index),
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('missing required args: --archive-url', result.stderr)


if __name__ == '__main__':
    unittest.main()
