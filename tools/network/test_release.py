"""Release verification must cover the exact files the browser will serve."""

from io import BytesIO
from pathlib import Path
import tarfile
import tempfile
from unittest import TestCase

from verify_archives import compare


class ReleaseFiles(TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.stage = Path(tmp.name, "game")
        self.file = self.stage / "assets/js/protocol_feed.js"
        self.file.parent.mkdir(parents=True)
        self.file.write_bytes(b"original")
        self.archive = Path(tmp.name, "bundle.tar.gz")
        self.name = "./assets/js/protocol_feed.js"

    def pack(self, *names):
        with tarfile.open(self.archive, "w:gz") as bundle:
            for name in names:
                entry = tarfile.TarInfo(name)
                entry.size = len(b"original")
                bundle.addfile(entry, BytesIO(b"original"))

    def test_game_and_host_archive_roots(self):
        self.pack(self.name)
        self.assertEqual(compare(self.archive, self.stage), 1)
        self.pack("kwt-host/assets/js/protocol_feed.js")
        self.assertEqual(compare(self.archive, self.stage, "kwt-host"), 1)

    def test_changed_module_even_at_the_same_size(self):
        self.pack(self.name)
        for contents in (b"origina!", b"origina", b"original+", b""):
            with self.subTest(contents=contents):
                self.file.write_bytes(contents)
                with self.assertRaisesRegex(ValueError, "protocol_feed.js differs"):
                    compare(self.archive, self.stage)

    def test_extra_file_in_the_public_tree(self):
        self.pack(self.name)
        (self.stage / "operator.key").write_bytes(b"fixture")
        with self.assertRaisesRegex(ValueError, "Missing from .*operator.key"):
            compare(self.archive, self.stage)

    def test_archive_entries_have_exactly_one_staged_file(self):
        for extra in (self.name, "other.js", "../outside.js"):
            with self.subTest(extra=extra):
                self.pack(self.name, extra)
                with self.assertRaisesRegex(ValueError, "Unexpected or duplicate"):
                    compare(self.archive, self.stage)
