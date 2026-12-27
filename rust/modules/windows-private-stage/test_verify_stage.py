# SPDX-License-Identifier: GPL-3.0-or-later
import hashlib
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import verify_stage as V


def sha(data):
    return hashlib.sha256(data).hexdigest()


def synthetic_pe(dll=False, machine=0x8664, magic=0x20B):
    data = bytearray(512)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 60, 128)
    struct.pack_into("<4sHHIIIHHH", data, 128, b"PE\0\0", machine, 1, 0, 0, 0,
                     240, 0x2002 if dll else 0x0002, magic)
    return bytes(data)


class Stage(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.stage = root / "candidate"
        self.stage.mkdir()
        self.manifest_path = root / "manifest.json"
        actual_ref, self.lock = V.checked_assets()
        self.ref = {"stage_reference_assets": {}, "package_source_locators_from_pinned_notice":
                    actual_ref["package_source_locators_from_pinned_notice"]}
        self.origins = {
            "ffmpeg": self.archive("ffmpeg-9.1-3"),
            "freetype": self.archive("freetype-2.15.0-1"),
            "libpng": self.archive("libpng-1.6.59-2"),
            "qt6-base": self.archive("qt6-base-6.12.1-3"),
            "qt6-svg": self.archive("qt6-svg-6.12.1-1"),
        }
        patcher = patch.object(V, "checked_assets", side_effect=lambda: (self.ref, self.lock))
        patcher.start()
        self.addCleanup(patcher.stop)
        self.manifest = dict(schema=1, purpose=V.PURPOSE, profile="daemon",
                             reference_commit=V.PIN, source_archive_sha256="f"*64, files={})
        self.write("LICENSE", b"test-only fixture\n")
        self.ref["stage_reference_assets"]["LICENSE"] = sha(b"test-only fixture\n")
        self.exe("glyphfall-windows-daemon.exe", sorted(V.FFMPEG | {"libfreetype-6.dll", "Kernel32.dll"}))
        for name in V.FFMPEG:
            self.dll(name, "ffmpeg")
        self.dll("libfreetype-6.dll", "freetype")

    @staticmethod
    def archive(pp):
        return "mingw-w64-ucrt-x86_64-" + pp + "-any.pkg.tar.zst"

    def write(self, name, data, **metadata):
        p = self.stage / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(data)
        self.manifest["files"][name] = dict(sha256=sha(data), bytes=len(data), **metadata)

    def exe(self, name, imports, delay=()):
        self.write(name, synthetic_pe(), owner="glyphfall-recovery",
                   pe=dict(kind="exe", imports=imports, delay_imports=list(delay)))

    def dll(self, name, owner, imports=(), delay=(), machine=0x8664, magic=0x20B):
        provenance = dict(owner=owner)
        if owner != "glyphfall-recovery":
            archive = self.origins[owner]
            provenance.update(archive=archive, archive_sha256=self.lock[archive],
                corresponding_source_locator=self.ref["package_source_locators_from_pinned_notice"][owner])
        self.write(name, synthetic_pe(True, machine=machine, magic=magic), **provenance,
                   pe=dict(kind="dll",imports=list(imports),delay_imports=list(delay)))

    def hybrid(self, linked=True):
        self.manifest["profile"]="hybrid-picker"
        self.exe("glyphfall-gui.exe", ["glyphfall_wire.dll"] if linked else [])
        self.dll("glyphfall_wire.dll", "glyphfall-recovery", imports=["Advapi32.DLL"])
        self.dll("platforms/qwindows.dll", "qt6-base", delay=["Kernel32.DLL"])
        self.dll("imageformats/qsvg.dll", "qt6-svg")
        self.write("qt.conf",V.QT_CONF)
        self.write("qml/QtQuick/Controls/qmldir",b"module QtQuick.Controls\n")

    def unified(self, *, linked_png=True):
        files = self.manifest["files"]
        (self.stage / V.STANDALONE).unlink()
        daemon_imports = files.pop(V.STANDALONE)["pe"]["imports"]
        self.manifest["profile"] = "unified-cli"
        self.exe(V.UNIFIED, daemon_imports, delay=["libpng16-16.dll"] if linked_png else [])
        self.dll("libpng16-16.dll", "libpng")

    def verify(self, **kw):
        self.manifest_path.write_text(json.dumps(self.manifest))
        return V.verify(self.stage, self.manifest_path, **kw)

    def test_passing_private_daemon_is_not_release_ready(self):
        result = self.verify()
        self.assertFalse(result["release_eligible"])
        self.assertEqual(result["native_runtime"], "unverified")
        self.assertEqual(result["known_ffmpeg_dlls"], sorted(V.FFMPEG))
        self.assertEqual(result["import_evidence"], "asserted_manifest_not_reparsed")
        self.assertIn("locators recorded only", result["corresponding_source"])

    def test_unified_can_pass_only_as_private_non_release(self):
        self.unified()
        result = self.verify()
        self.assertEqual(result["profile"], "unified-cli")
        self.assertEqual(result["native_runtime"], "unverified")
        self.assertFalse(result["release_eligible"])
        self.assertIn("libpng", result["third_party_package_claims"])
        self.assertEqual(result["import_evidence"], "asserted_manifest_not_reparsed")

    def test_unified_needs_expected_name_and_first_party_owner(self):
        self.unified()
        files = self.manifest["files"]
        with patch.dict(files[V.UNIFIED], owner="ffmpeg"):
            with self.assertRaisesRegex(ValueError, "Missing first-party provenance"):
                self.verify()
        (self.stage / V.UNIFIED).unlink()
        files.pop(V.UNIFIED)
        self.exe("not-glyphfall.exe", sorted(V.FFMPEG))
        with self.assertRaisesRegex(ValueError, "inventory differs.*glyphfall.exe"):
            self.verify()

    def test_unified_rejects_legacy_daemon_and_picker_mix(self):
        self.unified()
        files = self.manifest["files"]
        self.exe(V.STANDALONE, sorted(V.FFMPEG))
        with self.assertRaisesRegex(ValueError, "Unexpected payload.*windows-daemon"):
            self.verify()
        (self.stage / V.STANDALONE).unlink()
        files.pop(V.STANDALONE)
        self.dll("glyphfall_wire.dll", "glyphfall-recovery")
        with self.assertRaisesRegex(ValueError, "Unexpected payload.*glyphfall_wire"):
            self.verify()

    def test_unified_rejects_additional_qt_and_qml_payloads(self):
        self.unified()
        for name, owner in (
            ("Qt6Core.dll", "qt6-base"),
            ("renamed.dll", "qt6-base"),
            ("imageformats/qjpeg.dll", "qt6-base"),
            ("qml/GlyphExtras/qmldir", None),
            ("qml/QtQuick/Controls/qmldir", None),
            ("extra.txt", None),
        ):
            with self.subTest(name=name):
                if owner is None:
                    self.write(name, b"test-only payload")
                else:
                    self.dll(name, owner)
                with self.assertRaisesRegex(ValueError, "Unexpected payload in unified CLI stage"):
                    self.verify()
                (self.stage / name).unlink()
                self.manifest["files"].pop(name)
        self.assertFalse(self.verify()["release_eligible"])

    def test_unified_allows_nested_pinned_assets(self):
        self.unified()
        rel, data = "shaders/test.glsl", b"test-only fixture\n"
        self.write(rel, data)
        self.ref["stage_reference_assets"][rel] = sha(data)
        self.assertFalse(self.verify()["release_eligible"])

    def test_wipe_override_is_exact_and_opt_in(self):
        self.unified()
        self.ref["stage_reference_assets"][V.WIPE] = sha(b"legacy")
        shader = (V.ROOT.parents[2] / V.WIPE).read_bytes().replace(b"\r\n", b"\n")
        standalone = (V.ROOT.parent / "offscreen" / V.WIPE).read_bytes().replace(b"\r\n", b"\n")
        self.assertEqual(shader, standalone)
        self.write(V.WIPE, shader)
        with self.assertRaisesRegex(ValueError, "Pinned resource differs"):
            self.verify()
        self.manifest["resource_overrides"] = {V.WIPE: V.WIPE_SHA256}
        self.assertEqual(self.verify()["resource_overrides"], {V.WIPE: sha(shader)})
        self.write(V.WIPE, b"modified")
        with self.assertRaisesRegex(ValueError, "Pinned resource differs"):
            self.verify()
        self.manifest["resource_overrides"] = {V.WIPE: sha(b"modified")}
        with self.assertRaisesRegex(ValueError, "Unrecognized resource override"):
            self.verify()

    def test_unified_needs_png_import_even_if_png_is_staged(self):
        self.unified(linked_png=False)
        with self.assertRaisesRegex(ValueError, "primary import evidence.*libpng16-16"):
            self.verify()

    def test_unified_png_delay_import_needs_root_payload(self):
        self.unified()
        (self.stage / "libpng16-16.dll").unlink()
        self.manifest["files"].pop("libpng16-16.dll")
        self.dll("unrelated/libpng16-16.dll", "libpng")
        with self.assertRaisesRegex(ValueError, "Unexpected payload.*libpng16-16"):
            self.verify()
        (self.stage / "unrelated/libpng16-16.dll").unlink()
        self.manifest["files"].pop("unrelated/libpng16-16.dll")
        with self.assertRaisesRegex(ValueError, "Unresolved static or delay.*libpng16-16"):
            self.verify()

    def test_hybrid_private_stage_only(self):
        self.hybrid()
        self.assertEqual(self.verify()["profile"], "hybrid-picker")

    def test_hybrid_must_link_bridge(self):
        self.hybrid(linked=False)
        with self.assertRaisesRegex(ValueError, "does not import"):
            self.verify()

    def test_delay_dependency_nested_is_not_a_root_module(self):
        self.hybrid()
        self.dll("qml/hidden.dll", "qt6-base")
        self.manifest["files"]["platforms/qwindows.dll"]["pe"]["delay_imports"].append("hidden.dll")
        with self.assertRaisesRegex(ValueError, "Unresolved static or delay"):
            self.verify()

    def test_missing_or_unlisted_files(self):
        (self.stage / "avcodec-63.dll").unlink()
        with self.assertRaisesRegex(ValueError, "inventory differs"):
            self.verify()
        self.dll("avcodec-63.dll", "ffmpeg")
        (self.stage / "extra.dll").write_bytes(b"fake")
        with self.assertRaisesRegex(ValueError, "inventory differs"):
            self.verify()

    def test_bad_hash_and_changed_reference_resource(self):
        (self.stage / "avcodec-63.dll").write_bytes(b"bad")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            self.verify()
        self.dll("avcodec-63.dll", "ffmpeg")
        self.write("LICENSE", b"new")
        with self.assertRaisesRegex(ValueError, "Pinned resource differs"):
            self.verify()

    def test_32_bit_or_wrong_kind_rejected(self):
        self.dll("avcodec-63.dll", "ffmpeg", machine=0x014c)
        with self.assertRaisesRegex(ValueError, "AMD64"):
            self.verify()
        self.dll("avcodec-63.dll", "ffmpeg")
        self.manifest["files"]["avcodec-63.dll"]["pe"]["kind"]="exe"
        with self.assertRaisesRegex(ValueError, "classification"):
            self.verify()

    def test_package_pin_and_corresponding_source_locator(self):
        row=self.manifest["files"]["avcodec-63.dll"]
        valid_archive=row["archive"]
        for edits in [dict(archive="different"),dict(archive_sha256="a"*64),
                      dict(corresponding_source_locator="https://example.test/random")]:
            with self.subTest(edits=edits), patch.dict(row, edits):
                with self.assertRaisesRegex(ValueError, "lock/source"):
                    self.verify()
        self.assertEqual(row["archive"],valid_archive)
        self.verify()

    def test_case_and_path_fail_closed(self):
        # Case-insensitive volumes cannot store both spellings. Supply the
        # second directory entry while exercising the real inventory walk.
        entries = Path.iterdir
        def collision(path):
            yield from entries(path)
            if path == self.stage:
                yield path / "AVCODEC-63.dll"
        with patch.object(Path, "iterdir", collision):
            with self.assertRaisesRegex(ValueError, "Windows case collision"):
                self.verify()
        for s in ["../bad","C:/tmp","X:stream","aux.dll","a/COM1.txt","a/nul","a/last.",r"x\y","x//y"]:
            with self.subTest(s=s), self.assertRaises(ValueError):
                V.safe_path(s)

    def test_symbolic_links_rejected(self):
        link = self.stage / "link"
        try:
            link.symlink_to(self.stage / "LICENSE")
        except OSError as exc:
            if getattr(exc, "winerror", None) != 1314:
                raise
            # Non-elevated Windows without Developer Mode. Simulate only
            # the reparse attribute, preserving the real verifier and walk.
            from types import SimpleNamespace
            link.touch()
            lstat = Path.lstat
            def reparse(path):
                info = lstat(path)
                if path == link:
                    return SimpleNamespace(st_mode=info.st_mode, st_file_attributes=0x400)
                return info
            with patch.object(Path, "lstat", reparse):
                with self.assertRaisesRegex(ValueError, "Link/reparse point"):
                    self.verify()
            return
        with self.assertRaisesRegex(ValueError, "Link/reparse point"):
            self.verify()

    def test_unconfirmed_system_and_system_dll_payload(self):
        row = self.manifest["files"]["avcodec-63.dll"]["pe"]["imports"]
        row.append("api-ms-win-example-unknown.dll")
        with self.assertRaisesRegex(ValueError, "Unresolved"):
            self.verify()
        row.clear()
        self.dll("KERNEL32.dll", "ffmpeg")
        with self.assertRaisesRegex(ValueError, "must not be staged"):
            self.verify()

    def test_release_mode_does_not_exist(self):
        self.manifest["purpose"]="release"
        with self.assertRaisesRegex(ValueError, "not a release tool"):
            self.verify()

    def test_reparse_mode_checks_full_import_evidence(self):
        def same(p):
            key = p.relative_to(self.stage).as_posix()
            rec = self.manifest["files"][key]["pe"]
            return set(map(str.lower, rec["imports"])), set(map(str.lower, rec["delay_imports"]))
        with patch.object(V, "inspect_imports", side_effect=same):
            self.assertEqual(self.verify(reparse=True)["import_evidence"], "parsed_against_candidate")
        with patch.object(V, "inspect_imports", return_value=(set(),set())):
            with self.assertRaisesRegex(ValueError, "parsed tables"):
                self.verify(reparse=True)

    def test_duplicate_json_and_whitespace_version(self):
        self.manifest_path.write_text('{"schema":1,"schema":1}')
        with self.assertRaisesRegex(ValueError, "Duplicate JSON"):
            V.verify(self.stage,self.manifest_path)
        self.manifest["schema"]=True
        with self.assertRaisesRegex(ValueError, "schema 1"):
            self.verify()

if __name__=="__main__":
    unittest.main()
