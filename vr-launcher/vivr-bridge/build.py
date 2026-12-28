"""Rebuild the opt-in LARP VIVR motion adapter with a clean pinned checkout."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

here = Path(__file__).resolve().parent
pin = "f01bf7af590f97a54bd65872495d5c6afb0f9f2e"
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--repository", default="https://github.com/vilaherba-design/gta6-vr.git",
                    help="upstream Git URL or path to an existing local mirror")
parser.add_argument("--output", type=Path, default=here.parent / "assets" / "vivr_larp.bin")
args = parser.parse_args()


def run(*cmd, **kwargs):
    subprocess.run(cmd, check=True, **kwargs)


def check_actions(source):
    """The bridge and LARP have to agree on action names."""
    xr = (here.parents[1] / "crates/larp-gpu/src/vr/openxr.rs").read_text(encoding="utf-8")
    known = set(re.findall(r'make_action\(\s*b"([a-z_]+)"', xr))
    bridge = source.read_text(encoding="utf-8")
    used = set(re.findall(r'"((?:btn|left|right|glove)_[a-z_]+)"', bridge))
    if not used or used - known:
        sys.exit(f"Unexpected OpenXR action names: {used - known}")
    print(f"Matched all {len(used)} bridge actions against LARP.", flush=True)


def check_inert(dll):
    for vr, bridge in [("1", "0"), ("0", "1"), ("0", "0")]:
        env = dict(os.environ, LARP_VR=vr, VIVR_PUENTE_LARPVR=bridge)
        run(sys.executable, "-I", "-c", "import ctypes,sys;ctypes.WinDLL(sys.argv[1])",
            dll, env=env)
        if (dll.parent / "vivr_host.log").exists():
            sys.exit("The bridge activated without both opt-ins")


with tempfile.TemporaryDirectory(prefix="larp-vivr-") as temp:
    root = Path(temp) / "src"
    run("git", "clone", "--no-hardlinks", "--no-checkout", "--", args.repository, root)
    run("git", "-C", root, "checkout", "--detach", pin)
    run(sys.executable, "-I", here / "prepare.py", root)
    source = root / "larpvr/host-bridge"
    check_actions(source / "src/bridge.rs")
    env = dict(os.environ, CARGO_TARGET_DIR=str(Path(temp) / "target"))
    run("cargo", "test", "--release", "--locked", cwd=source, env=env)
    run("cargo", "build", "--release", "--locked", cwd=source, env=env)
    dll = Path(temp) / "target/release/vivr_host.dll"
    check_inert(dll)
    args.output.parent.mkdir(exist_ok=True, parents=True)
    shutil.copyfile(dll, args.output)
    print(f"Updated {args.output}")
