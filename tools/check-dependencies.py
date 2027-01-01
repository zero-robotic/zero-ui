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
    "rich-editor": {"zui"},
    "minimal": {"zui"},
    "zui": {"zui-render", "zui-render-vello", "zui-render-skia", "zui-backend-winit", "zui-api", "zui-types", "zui-paint", "zui-platform", "zui-theme", "zui-widgets", "zui-app", "zui-layout", "zui-text", "zui-image", "zui-extras"},
    "zui-opengl": {"zui-types", "zui-api", "zui-paint", "zui-core", "zui-layout", "zui-text", "zui-render-vello"},
    "opengl": {"zui", "zui-opengl", "zui-render-vello"},
    "widgets": {"zui"},

    "zui-types": set(),
    "zui-state": set(),
    "zui-image": {"zui-types", "zui-paint"},
    "zui-extras": {"zui-paint", "zui-api", "zui-types", "zui-theme", "zui-widgets"},
    "zui-theme": {"zui-types"},
    "zui-input": {"zui-types"},
    "zui-api": {"zui-types", "zui-paint", "zui-input"},
    "zui-layout": {"zui-types", "zui-api"},
    "zui-text": {"zui-types", "zui-api", "zui-paint"},
    "zui-widgets": {"zui-types", "zui-api", "zui-paint", "zui-theme"},
    "zui-core": {"zui-types", "zui-api", "zui-paint"},
    "zui-paint": {"zui-types"},
    "zui-render-vello": {"zui-types", "zui-paint", "zui-image", "zui-render", "zui-platform"},
    "zui-render-skia": {"zui-types", "zui-paint", "zui-render", "zui-platform"},
    "zui-platform": {"zui-types", "zui-paint", "zui-input"},
    "zui-backend-winit": {"zui-types", "zui-paint", "zui-platform"},
    "zui-app": {
        "zui-api", "zui-core", "zui-state",
        "zui-types", "zui-paint", "zui-platform", "zui-backend-winit",
        "zui-render",
    },
    "zui-render": {"zui-paint", "zui-platform"},
    "zui-window-check": {"zui", "zui-render-vello", "zui-image", "zui-core", "zui-types", "zui-paint", "zui-platform", "zui-app", "zui-api", "zui-layout", "zui-text", "zui-theme", "zui-widgets"},
    "zui-render-check": {"zui-image", "zui-extras", "zui-types", "zui-paint", "zui-api", "zui-layout", "zui-core", "zui-text", "zui-widgets", "zui-theme", "zui-render-vello", "custom-widget"},
    "custom-widget": {"zui-api", "zui-paint", "zui-types"},
}


DEV_ONLY = {
    name: {"zui-app", "zui-core", "zui-layout", "zui-text"}
    for name in ("minimal", "widgets")
}
DEV_ONLY["custom-widget"] = {"zui"}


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
    for features, forbidden in (
        ([], {"zui-api", "zui-types", "zui-paint", "zui-theme", "zui-widgets"}),
        (["--features", "charts"], {"zui-widgets", "zui-core", "zui-app"}),
        (["--features", "dashboard"], {"zui-core", "zui-app", "zui-render-vello", "zui-render-skia"}),
    ):
        selected = selected_dependencies("zui-extras", features)
        for dependency in selected & forbidden:
            failures.append(f"zui-extras {features or 'empty'} unexpectedly depends on {dependency}")
    for features, clipboard_expected in (
        ([], False),
        (["--features", "clipboard"], True),
        (["--features", "clipboard-wayland"], True),
    ):
        selected = selected_dependencies("zui-app", features)
        if ("arboard" in selected) != clipboard_expected:
            failures.append(f"zui-app {features or 'empty'} has unexpected clipboard dependencies")
    # Window contracts and application runtime must not pull in either engine.
    vello = {"zui-render-vello", "vello_common", "vello_cpu", "vello_gpu", "wgpu"}
    skia = {"zui-render-skia", "skia-safe", "skia-bindings"}
    for package in ("zui-render", "zui-app"):
        for dependency in selected_dependencies(package) & (vello | skia):
            failures.append(f"{package} unexpectedly depends on {dependency}")
    for feature in ("desktop", "software", "skia", "skia-metal", "skia-opengl"):
        selected = selected_dependencies("zui", ["--features", feature])
        forbidden = vello if feature.startswith("skia") else vello | skia
        for dependency in selected & forbidden:
            failures.append(f"zui {feature} unexpectedly depends on {dependency}")
    # The facade without desktop must not pull windowing, shaping or renderers.
    selected = selected_dependencies("zui")
    for dependency in selected & {"zui-app", "zui-core", "winit", "zui-layout", "zui-text", "parley", "wgpu", "vello_cpu", "arboard", "zui-image", "zui-extras"}:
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
