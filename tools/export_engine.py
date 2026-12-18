"""Export the engine as a standalone Cargo workspace. Requires Python 3.11+."""
import argparse
import json
from pathlib import Path
import shutil
import tomllib


def inline(value):
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{k} = {inline(v)}" for k, v in value.items()) + " }"
    return json.dumps(value)  # strings, booleans and lists are valid inline TOML


def export(dest):
    root = Path(__file__).resolve().parents[1]
    src = root / "engine"
    if dest == src or src in dest.parents or dest.exists():
        raise SystemExit("Choose a new directory outside the engine source.")
    workspace = tomllib.loads((root / "Cargo.toml").read_text("utf8"))["workspace"]
    members = [m.removeprefix("engine/") for m in workspace["members"] if m.startswith("engine/")]
    # Copy crates as units, including the fingerprint build scripts, WGSL
    # and test fixtures. Never copy the game's assets or target directory.
    dest.mkdir(parents=True)
    deps = set()
    for member in members:
        crate = tomllib.loads((src / member / "Cargo.toml").read_text("utf8"))
        for section in [crate, *crate.get("target", {}).values()]:
            for key in ("dependencies", "build-dependencies", "dev-dependencies"):
                deps.update(k for k, v in section.get(key, {}).items() if isinstance(v, dict) and v.get("workspace"))
        shutil.copytree(src / member, dest / member, ignore=shutil.ignore_patterns("target", ".git"))
    for name in ("LICENSE", "README.md"):
        shutil.copy2(src / name, dest / name)
    lines = ["[workspace]", 'resolver = "2"', f"members = {inline(members)}",
             "", "[workspace.package]", f"edition = {inline(workspace['package']['edition'])}",
             "", "[workspace.dependencies]"]
    lines += [f"{k} = {inline(workspace['dependencies'][k])}" for k in sorted(deps)]
    (dest / "Cargo.toml").write_text("\n".join(lines) + "\n", "utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    export(parser.parse_args().directory.resolve())
