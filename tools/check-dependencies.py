#!/usr/bin/env python3
"""Enforce internal edges, including optional/dev/build/target dependencies.

Use Cargo metadata rather than source-text matching: aliases and optional edges
are checked even when a particular feature is not selected.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
ALLOWED = {
    "zui": {"zui-render", "zui-core", "zui-desktop", "zui-widgets", "zui-image",
            "zui-render-vello", "zui-render-skia", "zui-extras"},
    "zui-render": set(),
    "zui-core": {"zui-render"},
    "zui-desktop": {"zui-core", "zui-render"},
    "zui-widgets": {"zui-core", "zui-render"},
    "zui-extras": {"zui-core", "zui-render", "zui-widgets"},
    "zui-image": {"zui-render"},
    "zui-opengl": {"zui-core", "zui-render"},
    "zui-render-vello": {"zui-render", "zui-image"},
    "zui-render-skia": {"zui-render"},
    "minimal": {"zui"},
    "rich-editor": {"zui"},
    "widgets": {"zui"},
    "opengl": {"zui", "zui-opengl", "zui-render-vello"},
    "custom-widget": {"zui-core", "zui-render"},
    "zui-window-check": {"zui", "zui-render-vello", "zui-image", "zui-core",
                         "zui-render", "zui-desktop", "zui-widgets"},
    "zui-render-check": {"zui-render-skia", "zui-extras", "zui-render", "zui-core", "zui-desktop",
                         "zui-widgets", "zui-render-vello"},
}

DEV_ONLY = {
    "widgets": {"zui-core", "zui-desktop"},
    "custom-widget": {"zui"},
    "zui-opengl": {"zui-desktop", "zui-render-vello"},
    "zui-render-check": {"custom-widget", "zui-image"},
}


def selected_dependencies(package, features=()):
    tree = subprocess.check_output([
        "cargo", "tree", "--offline", "--locked", "-p", package,
        "--no-default-features", *features,
        "--edges", "normal,build", "--prefix", "none", "--format", "{p}",
    ], cwd=ROOT, text=True)
    return {line.split()[0] for line in tree.splitlines() if line.strip()}


def main():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--offline"], cwd=ROOT
    ))
    members = set(metadata["workspace_members"])
    packages = {p["name"]: p for p in metadata["packages"] if p["id"] in members}
    failures = []
    for name in sorted((ALLOWED.keys() | DEV_ONLY.keys()) - packages.keys()):
        failures.append(f"{name}: dependency policy references an unknown package")
    for name, targets in (*ALLOWED.items(), *DEV_ONLY.items()):
        for target in sorted(targets - packages.keys()):
            failures.append(f"{name}: dependency policy references unknown package {target}")
    graph = {}
    for name, package in packages.items():
        if name not in ALLOWED:
            failures.append(f"{name}: missing dependency policy")
        edges = {d["name"] for d in package["dependencies"] if d["name"] in packages}
        graph[name] = edges
        for dependency in package["dependencies"]:
            target = dependency["name"]
            if target not in edges or target in ALLOWED.get(name, set()):
                continue
            if dependency["kind"] == "dev" and target in DEV_ONLY.get(name, set()):
                continue
            failures.append(f"forbidden edge: {name} -> {target}")
    visiting, done = set(), set()

    def visit(name):
        if name in visiting:
            failures.append(f"dependency cycle through {name}")
            return
        if name in done:
            return
        visiting.add(name)
        for dependency in graph[name]:
            visit(dependency)
        visiting.remove(name)
        done.add(name)

    for name in graph:
        visit(name)
    # Inspect selected transitive dependencies too: an isolated CPU application
    # must not acquire a GPU stack through a renamed or external dependency.
    for feature, forbidden in (
        ("cpu", {"skia-safe", "wgpu", "wgpu-core", "wgpu-hal", "vello_gpu"}),
        ("gpu", {"skia-safe", "vello_cpu"}),
    ):
        for application in ("zui", "minimal", "rich-editor", "zui-render-check", "zui-window-check", "widgets"):
            selected = selected_dependencies(application, ["--features", feature])
            for dependency in selected & forbidden:
                failures.append(f"{application} {feature}-only build unexpectedly depends on {dependency}")
    for package, features, forbidden in (
        ("zui-extras", [], {"zui-core", "zui-render", "zui-widgets"}),
        ("zui-extras", ["--features", "dashboard"], {"zui-desktop", "zui-render-vello", "zui-render-skia"}),
        ("zui-desktop", ["--features", "layout"], {"winit", "parley"}),
        ("zui-desktop", ["--features", "text"], {"winit", "taffy"}),
        ("zui-desktop", ["--features", "runtime"], {"parley", "taffy", "softbuffer"}),
        ("zui-render-check", ["--features", "cpu"], {"winit"}),
    ):
        for dependency in selected_dependencies(package, features) & forbidden:
            failures.append(f"{package} {features or 'empty'} unexpectedly depends on {dependency}")
    for features, clipboard_expected in (
        ([], False),
        (["--features", "clipboard"], True),
        (["--features", "clipboard-wayland"], True),
    ):
        selected = selected_dependencies("zui-desktop", features)
        if ("arboard" in selected) != clipboard_expected:
            failures.append(f"zui-desktop {features or 'empty'} has unexpected clipboard dependencies")
    # Window contracts and application runtime must not pull in either engine.
    vello = {"zui-render-vello", "vello_common", "vello_cpu", "vello_gpu", "wgpu"}
    skia = {"zui-render-skia", "skia-safe", "skia-bindings"}
    for package in ("zui-render", "zui-desktop"):
        for dependency in selected_dependencies(package) & (vello | skia):
            failures.append(f"{package} unexpectedly depends on {dependency}")
    for feature in ("desktop", "software", "skia", "skia-metal", "skia-opengl"):
        selected = selected_dependencies("zui", ["--features", feature])
        forbidden = vello if feature.startswith("skia") else vello | skia
        for dependency in selected & forbidden:
            failures.append(f"zui {feature} unexpectedly depends on {dependency}")
    # The facade without desktop must not pull windowing, shaping or renderers.
    selected = selected_dependencies("zui")
    for dependency in selected & {"zui-desktop", "winit", "taffy", "parley", "wgpu", "vello_cpu", "arboard", "zui-image", "zui-extras"}:
        failures.append(f"zui without features unexpectedly depends on {dependency}")
    for features, expected in ((["--features", "cpu"], False), (["--features", "cpu,clipboard"], True)):
        selected = selected_dependencies("zui", features)
        if ("arboard" in selected) != expected:
            failures.append(f"zui {features} has unexpected clipboard dependencies")
    default_tree = subprocess.check_output([
        "cargo", "tree", "--offline", "--locked", "-p", "zui",
        "--edges", "normal,build", "--prefix", "none", "--format", "{p}",
    ], cwd=ROOT, text=True)
    default_names = {line.split()[0] for line in default_tree.splitlines() if line.strip()}
    for dependency in default_names & {"skia-safe", "vello_cpu", "arboard", "zui-extras"}:
        failures.append(f"zui defaults unexpectedly depend on {dependency}")
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    print(f"Dependency policy passed: {len(packages)} packages; internal edges and Vello CPU/GPU and Skia isolation checked.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
