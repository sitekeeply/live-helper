import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "packaging"))
from semver import bump_for, merged_pull_requests, next_version, version_tuple


class ReleaseVersionTest(unittest.TestCase):
    def test_patch_and_legacy(self):
        self.assertEqual(next_version(["v0.0.1", "0.00.2", "0.0.2-beta.1"], "patch"), "0.0.1")
        self.assertEqual(next_version(["0.0.1"], "patch"), "0.0.2")
        self.assertEqual(next_version(["0.0.9", "0.0.10", "1.0.0"], "patch"), "1.0.1")
        self.assertIsNone(version_tuple("v2.0.0"))

    def test_minor_and_major(self):
        self.assertEqual(next_version(["1.9.2", "1.10.0"], "minor"), "1.11.0")
        self.assertEqual(next_version(["1.99.3", "2.0.0"], "major"), "3.0.0")

    def test_labels(self):
        self.assertEqual(bump_for([]), "patch")
        self.assertEqual(bump_for(["unrelated"]), "patch")
        self.assertEqual(bump_for(["release:minor"]), "minor")
        self.assertEqual(bump_for(["release:major"]), "major")
        with self.assertRaises(ValueError):
            bump_for(["release:minor", "release:major"])

    def test_direct_push_and_unmerged_pr_do_not_qualify(self):
        good = {
            "merge_commit_sha": "abc",
            "merged_at": "2026-12-19T00:00:00Z",
            "base": {"ref": "main", "repo": {"full_name": "sitekeeply/project"}},
        }
        candidate = [
            dict(good, merge_commit_sha="old"),
            dict(good, merged_at=None),
            dict(good, base={"ref": "dev", "repo": {"full_name": "sitekeeply/project"}}),
            good,
        ]
        self.assertEqual(merged_pull_requests(candidate, "new", "sitekeeply/project"), [])
        self.assertEqual(merged_pull_requests(candidate, "abc", "other/project"), [])
        self.assertEqual(merged_pull_requests(candidate, "abc", "sitekeeply/project"), [good])
