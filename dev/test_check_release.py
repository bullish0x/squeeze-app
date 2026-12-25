"""The release check must refuse a missing platform or an old file. Run: python dev/test_check_release.py"""
import hashlib
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "packaging"))
import check_release as c

V = "1.2.3"
GOOD = (c.PACKAGE, V, 1002003, False, [c.SIGNER])


class CheckRelease(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        for name in c.DESKTOP:
            (self.dir / name).write_bytes(b"\0TheSqueeze/" + V.encode() + b"\0" + name.encode())
        with zipfile.ZipFile(self.dir / "squeeze-mac.zip", "w") as z:
            z.writestr("The Squeeze.app/Contents/MacOS/squeeze", b"TheSqueeze/" + V.encode())
        (self.dir / c.ANDROID).write_bytes(b"apk")
        self.sums()

    def sums(self):
        (self.dir / "SHA256SUMS").write_text("".join(
            f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in sorted(self.dir.iterdir()) if p.name != "SHA256SUMS"))

    def check(self, apk=GOOD):
        return c.problems(self.dir, V, lambda path: apk)

    def test_complete(self):
        self.assertEqual(self.check(), [])

    def test_every_missing_file(self):
        for name in c.FILES + ["SHA256SUMS"]:
            data = (self.dir / name).read_bytes()
            (self.dir / name).unlink()
            self.assertIn(f"{name} is missing", self.check())
            (self.dir / name).write_bytes(data)

    def test_old_android(self):
        found = self.check((c.PACKAGE, "0.9.1", 9001, False, [c.SIGNER]))
        self.assertEqual(len(found), 1)
        self.assertIn("is 0.9.1, not 1.2.3", found[0])

    def test_android_that_cannot_update(self):
        for bad in [(c.PACKAGE, V, 1, False, [c.SIGNER]), (c.PACKAGE, V, 1002003, True, [c.SIGNER]),
                    (c.PACKAGE, V, 1002003, False, ["0" * 64]), (c.PACKAGE, V, 1002003, False, []),
                    (c.PACKAGE + ".test", V, 1002003, False, [c.SIGNER])]:
            self.assertEqual(len(self.check(bad)), 1, bad)

    def test_old_desktop(self):
        for name in c.DESKTOP:
            (self.dir / name).write_bytes(b"TheSqueeze/1.2.2")
        self.sums()
        self.assertEqual(len(self.check()), len(c.DESKTOP))

    def test_checksums(self):
        (self.dir / "squeeze-mac").write_bytes(b"TheSqueeze/1.2.3 changed")
        self.assertEqual(self.check(), ["SHA256SUMS is wrong for squeeze-mac"])

    def test_site(self):
        text = "# note\n" + "".join(f"{c.sha256(self.dir / n)}  {n}  5\n" for n in c.DESKTOP)
        self.assertEqual(c.site_problems(self.dir, text), [f"gpu.tanggang.life serves no {c.ANDROID}"])


if __name__ == "__main__":
    unittest.main()
