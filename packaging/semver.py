import re

STABLE = re.compile(r"(0|[1-9][0-9]*)[.](0|[1-9][0-9]*)[.](0|[1-9][0-9]*)")


def version_tuple(tag):
    match = STABLE.fullmatch(tag)
    return tuple(map(int, match.groups())) if match else None


def bump_for(labels):
    labels = set(labels)
    if {"release:major", "release:minor"} <= labels:
        raise ValueError("Choose only one of release:major and release:minor")
    if "release:major" in labels:
        return "major"
    if "release:minor" in labels:
        return "minor"
    return "patch"


def next_version(tags, bump):
    versions = [v for tag in tags if (v := version_tuple(tag)) is not None]
    major, minor, patch = max(versions, default=(0, 0, 0))
    if bump == "major":
        return f"{major + 1}.0.0"
    if bump == "minor":
        return f"{major}.{minor + 1}.0"
    if bump == "patch":
        return f"{major}.{minor}.{patch + 1}"
    raise ValueError("Unrecognized release bump")


def merged_pull_requests(prs, source, repo):
    return [
        pr
        for pr in prs
        if pr.get("merge_commit_sha") == source
        and pr.get("merged_at")
        and pr.get("base", {}).get("ref") == "main"
        and pr.get("base", {}).get("repo", {}).get("full_name") == repo
    ]
