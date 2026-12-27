import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

from build_native import assets
from semver import bump_for, merged_pull_requests, next_version, version_tuple


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def sh(*args):
    subprocess.run(args, check=True)


source = os.environ["RELEASE_SOURCE"]
mode = sys.argv[1]
if not re.fullmatch(r"[0-9a-f]{40}", source):
    raise SystemExit("Invalid release source")


def release_bump():
    event = os.environ["GITHUB_EVENT_NAME"]
    if event not in {"push", "workflow_dispatch"} or os.environ["GITHUB_REF"] != "refs/heads/main":
        return None
    manual = event == "workflow_dispatch"
    repo = os.environ["GITHUB_REPOSITORY"]
    attempts = 1 if manual else 5
    for attempt in range(attempts):
        found = json.loads(
            subprocess.check_output(
                ["gh", "api", f"repos/{repo}/commits/{source}/pulls", "--paginate", "--slurp"], text=True
            )
        )
        exact = merged_pull_requests((pr for page in found for pr in page), source, repo)
        if len(exact) > 1:
            raise SystemExit("Multiple merged pull requests matched the exact main SHA")
        if exact:
            return bump_for([entry["name"] for entry in exact[0].get("labels", [])])
        if attempt + 1 < attempts:
            time.sleep(4)
    return "patch" if manual else None


bump = release_bump() if mode == "prepare" else os.environ["RELEASE_BUMP"]
if bump is None:
    print("Direct push or non-main dispatch: no release planned")
    sys.exit(0)
git("fetch", "--tags", "origin")
numeric = [x for x in git("tag", "--list").splitlines() if version_tuple(x) is not None]
matching = [x for x in numeric if git("rev-parse", f"refs/tags/{x}^{{}}") == source]
if len(matching) > 1:
    raise SystemExit("Multiple release tags on this source")
ver = matching[0] if matching else next_version(numeric, bump)
if mode == "prepare":
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
        print(f"version={ver}", file=f)
        print(f"bump={bump}", file=f)
        print("eligible=true", file=f)
elif mode == "publish":
    if ver != os.environ["RELEASE_VERSION"]:
        raise SystemExit("Version allocation changed; retry this workflow")
    repo = os.environ["GITHUB_REPOSITORY"]
    target = "refs/tags/" + ver
    files = [str(x) for x in sorted(Path("release").glob("*")) if x.is_file()]
    if {Path(f).name for f in files} != {*assets(ver), "SHA256SUMS"}:
        raise SystemExit("Incomplete release assets; no tag created")
    remote = git("ls-remote", "origin", target, target + "^{}").splitlines()
    refs = {row.split()[1]: row.split()[0] for row in remote}
    if refs and refs.get(target + "^{}", refs.get(target)) != source:
        raise SystemExit("Tag exists at another commit; not publishing")
    found = subprocess.run(
        ["gh", "release", "view", ver, "--repo", repo, "--json", "isDraft,targetCommitish,tagName,body"],
        capture_output=True,
        text=True,
    )
    args = ["--repo", repo]
    marker = f"<!-- live-helper-release:{source} -->"
    if found.returncode == 0:
        release = json.loads(found.stdout)
        if not release["isDraft"]:
            if not refs:
                raise SystemExit("Published release did not have the expected tag")
            print(f"{ver} already published; preserving existing assets")
            sys.exit(0)
        if (
            release["targetCommitish"] != source
            or release["tagName"] != ver
            or marker not in (release["body"] or "")
        ):
            raise SystemExit("Existing draft did not come from this source; not replacing")
    else:
        if "not found" not in found.stderr.lower():
            raise SystemExit(found.stderr)
        sh(
            "gh",
            "release",
            "create",
            ver,
            *args,
            "--draft",
            "--target",
            source,
            "--generate-notes",
            "--notes",
            marker
            + f"\n\n[Installation guide](https://github.com/{repo}/blob/{ver}/README.md) · "
            + f"[Chinese guide](https://github.com/{repo}/blob/{ver}/README.zh-CN.md)\n\n"
            + "Run the .exe on Windows, open Install Live Helper.app from the .zip on macOS, "
            + "or install the .deb on Ubuntu. For Linux per-user setup, make the .run executable and run it. "
            + "Open http://127.0.0.1:7860. No system Python or uv is required. "
            + "First start downloads the engine libraries and model data in the background.",
            "--title",
            repo.split("/")[-1] + " " + ver,
        )
    sh("gh", "release", "upload", ver, *args, "--clobber", *files)
    # Publishing the completed draft creates the tag. Do not push a tag separately.
    remote = git("ls-remote", "origin", target, target + "^{}").splitlines()
    refs = {row.split()[1]: row.split()[0] for row in remote}
    if refs and refs.get(target + "^{}", refs.get(target)) != source:
        raise SystemExit("Tag appeared at another commit; draft remains unpublished")
    sh("gh", "release", "edit", ver, *args, "--draft=false", "--latest")
else:
    raise SystemExit("Unsupported release mode")
