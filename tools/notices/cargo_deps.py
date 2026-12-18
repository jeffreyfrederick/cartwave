#!/usr/bin/env python3
"""Writes the Rust dependency list in THIRD_PARTY_NOTICES.md from Cargo.lock (RL1).

    python3 tools/notices/cargo_deps.py           rewrites the section between the cargo-deps markers
    python3 tools/notices/cargo_deps.py --check   exits 1 when the section is out of date

It asks cargo (`cargo metadata --locked --offline`, no network, nothing compiled) which locked packages each release
target pulls in (Linux x86_64, Windows x86_64, macOS arm64), and lists their union with the license each one declares
in its own Cargo.toml. Every other package in Cargo.lock (for platforms Cartwave doesn't ship on) is named in a
second list, so the two lists together cover Cargo.lock exactly; crates/ui/tests/third_party_notices.rs checks that.
"""
import json
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
NOTICES = ROOT / "THIRD_PARTY_NOTICES.md"
BEGIN = "<!-- cargo-deps:begin (tools/notices/cargo_deps.py writes this section) -->"
END = "<!-- cargo-deps:end -->"
TARGETS = ["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "aarch64-apple-darwin"]


def metadata(target):
    cmd = ["cargo", "metadata", "--locked", "--offline", "--format-version", "1", "--filter-platform", target]
    out = subprocess.run(
        cmd,
        cwd=ROOT, check=True, capture_output=True, text=True,
    ).stdout
    return json.loads(out)


def source_link(p):
    src = p.get("source") or ""
    if src.startswith("git+"):
        return src[4:].split("?")[0].split("#")[0]
    return p.get("repository") or f"https://crates.io/crates/{p['name']}"


def section():
    shipped = {}
    everything, members = {}, set()
    for t in TARGETS:
        m = metadata(t)
        members |= set(m["workspace_members"])
        everything.update({p["id"]: p for p in m["packages"]})
        for node in m["resolve"]["nodes"]:
            if node["id"] not in members:
                shipped.setdefault(node["id"], set()).add(t)
    short = {"x86_64-unknown-linux-gnu": "Linux", "x86_64-pc-windows-msvc": "Windows", "aarch64-apple-darwin": "macOS"}
    rows = []
    for pid, ts in shipped.items():
        p = everything[pid]
        where = "all" if len(ts) == len(TARGETS) else ", ".join(short[t] for t in TARGETS if t in ts)
        lic = (p.get("license") or ("see " + p["license_file"] if p.get("license_file") else "none declared"))
        rows.append((p["name"].lower(), p["name"], p["version"], " OR ".join(x.strip() for x in lic.split("/")), where, source_link(p)))
    rows.sort()
    # Every other locked package, read from Cargo.lock itself (cargo would need their sources to describe them).
    listed = {(everything[pid]["name"], everything[pid]["version"]) for pid in shipped}
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))["package"]
    others = sorted({(p["name"].lower(), p["name"], p["version"]) for p in lock if "source" in p and (p["name"], p["version"]) not in listed})
    by_license = {}
    for r in rows:
        by_license[r[3]] = by_license.get(r[3], 0) + 1
    lines = [BEGIN, ""]
    lines.append(f"{len(rows)} crates are compiled into Cartwave's release programs (Linux, Windows and macOS together; build")
    lines.append("scripts and code generators included). Licenses as each crate declares them, by count:")
    lines.append("")
    for lic, n in sorted(by_license.items(), key=lambda x: (-x[1], x[0])):
        lines.append(f"- {lic}: {n}")
    lines += ["", "| Crate | Version | License | Built for | Source |", "|---|---|---|---|---|"]
    for _, name, ver, lic, where, link in rows:
        lines.append(f"| {name} | {ver} | {lic} | {where} | {link} |")
    lines += ["", "In `Cargo.lock` but in none of the three release programs (other platforms such as Android, iOS, the web):", ""]
    lines.append((", ".join(f"{name} {ver}" for _, name, ver in others) or "none") + ".")
    lines += ["", END]
    return "\n".join(lines)


def main():
    text = NOTICES.read_text(encoding="utf-8")
    if BEGIN not in text or END not in text:
        sys.exit(f"{NOTICES.name}: the cargo-deps markers are missing")
    head, rest = text.split(BEGIN, 1)
    _, tail = rest.split(END, 1)
    new = head + section() + tail
    if "--check" in sys.argv[1:]:
        if new != text:
            sys.exit(f"{NOTICES.name} is out of date: run python3 tools/notices/cargo_deps.py")
        print("up to date")
        return
    NOTICES.write_text(new, encoding="utf-8")
    print(f"wrote {NOTICES.name}")


if __name__ == "__main__":
    main()
