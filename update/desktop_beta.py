"""Validate desktop beta identity and request unsigned builds without publishing."""
import argparse
import json
import plistlib
import re
import subprocess
from pathlib import Path

import channels

ROOT = Path(__file__).resolve().parents[1]
REPO = "ugotmessage/KeyKey"


def version(root=ROOT):
    loaders = root / "Source/Loaders"
    with (loaders / "OSX-IMK/Takao-Info.plist").open("rb") as stream:
        info = plistlib.load(stream)
    value = info["KeyKeyReleaseVersion"]
    base, kind, _ = channels.parse_version(value)
    if kind != "beta" or info["CFBundleShortVersionString"] != base or info["CFBundleVersion"] != base:
        raise ValueError("Expected matching macOS beta and product versions")
    for target in ("Linux-IME", "Windows-TSF"):
        cmake = (loaders / target / "CMakeLists.txt").read_text(encoding="utf-8")
        if not re.search(r"^project\(\S+ VERSION " + re.escape(base) + r" LANGUAGES\b", cmake, re.M):
            raise ValueError(f"{target} product version differs from {base}")
    return value


def run(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def dispatch(platforms):
    value = version()
    sha = run("git", "rev-parse", "HEAD")
    branch = run("git", "symbolic-ref", "--short", "HEAD")
    if not branch.startswith("build/desktop-beta/"):
        raise ValueError("Use a dedicated build/desktop-beta/ branch")
    if run("git", "status", "--porcelain", "--untracked-files=no"):
        raise ValueError("Commit tracked changes first")
    for platform in platforms:
        remote = run("gh", "api", f"repos/{REPO}/git/ref/heads/{branch}", "--jq", ".object.sha")
        if remote != sha:
            raise ValueError("Remote branch moved")
        workflow, inputs = {
            "linux": ("linux-ci.yml", {}),
            "windows": ("package-windows.yml", {"checks": "package", "release_tag": "v" + value}),
            "macos": ("package-macos.yml", {"checks": "package"}),
        }[platform]
        print(platform, value, sha, flush=True)
        subprocess.run(
            ["gh", "workflow", "run", workflow, "-R", REPO, "--ref", branch, "--json"],
            input=json.dumps(inputs), text=True, check=True, cwd=ROOT)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--dispatch", nargs="+", choices=["windows", "linux", "macos"])
    args = parser.parse_args()
    if args.dispatch:
        dispatch(args.dispatch)
    else:
        print(version())
