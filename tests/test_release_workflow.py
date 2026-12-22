"""Run the Actions prepare/publish entrypoint with only Git and GitHub CLI calls mocked."""

import json
import os
import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "packaging"))
from build_native import assets

PACKAGING = Path(__file__).resolve().parents[1] / "packaging"


class ReleaseWorkflow(unittest.TestCase):
    source = "a" * 40
    repo = "owner/repo"

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, os.getcwd())
        os.chdir(tmp.name)
        self.environment = dict(
            RELEASE_SOURCE=self.source,
            GITHUB_REPOSITORY=self.repo,
            GITHUB_REF="refs/heads/main",
            GITHUB_EVENT_NAME="push",
            GITHUB_OUTPUT="result",
            RELEASE_BUMP="minor",
            RELEASE_VERSION="0.1.0",
        )
        self.calls = []
        self.pull_requests = []
        self.remote = ""

    def output(self, cmd, **kwargs):
        if cmd[:2] == ["gh", "api"]:
            return json.dumps([self.pull_requests])
        if cmd[:2] == ["git", "ls-remote"]:
            return self.remote
        if cmd[:2] in (["git", "fetch"], ["git", "tag"]):
            return ""
        self.fail(cmd)

    def gh(self, args, **kwargs):
        self.calls.append(args)
        if args[:3] == ["gh", "release", "view"]:
            return subprocess.CompletedProcess(args, 1, "", "release not found")
        return subprocess.CompletedProcess(args, 0)

    def invoke(self, mode):
        with (
            patch.dict(os.environ, self.environment),
            patch.object(sys, "argv", ["release_version.py", mode]),
            patch("subprocess.check_output", side_effect=self.output),
            patch("subprocess.run", side_effect=self.gh),
            patch("time.sleep"),
        ):
            runpy.run_path(str(PACKAGING / "release_version.py"))

    def test_only_exact_merges_or_manual_runs_allocate(self):
        with self.assertRaises(SystemExit) as result:
            self.invoke("prepare")
        self.assertEqual(result.exception.code, 0)
        self.assertFalse(Path("result").exists())
        self.environment["GITHUB_EVENT_NAME"] = "workflow_dispatch"
        self.invoke("prepare")
        self.assertIn("version=0.0.1", Path("result").read_text())
        self.environment["GITHUB_EVENT_NAME"] = "push"
        self.pull_requests = [
            {
                "base": {"ref": "main", "repo": {"full_name": self.repo}},
                "merged_at": "2026-01-01",
                "merge_commit_sha": self.source,
                "labels": [{"name": "release:minor"}],
            }
        ]
        self.invoke("prepare")
        self.assertIn("version=0.1.0", Path("result").read_text())
        self.assertEqual(self.calls, [])

    def test_draft_requires_all_platforms_and_correct_tag(self):
        release = Path("release")
        release.mkdir()
        with self.assertRaisesRegex(SystemExit, "Incomplete"):
            self.invoke("publish")
        for file in assets("0.1.0") + ["SHA256SUMS"]:
            (release / file).write_bytes(b"package")
        self.remote = "b" * 40 + "\trefs/tags/0.1.0"
        with self.assertRaisesRegex(SystemExit, "another commit"):
            self.invoke("publish")
        self.assertEqual(self.calls, [])
        self.remote = ""
        self.invoke("publish")
        self.assertEqual([args[2] for args in self.calls], ["view", "create", "upload", "edit"])
        self.assertIn("--draft", self.calls[1])
        self.assertIn(self.source, self.calls[1])
        self.assertIn("--draft=false", self.calls[-1])
