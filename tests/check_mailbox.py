"""Run actual AP mailbox assembly in a Linux x86-64 userspace harness."""
from pathlib import Path
import subprocess, tempfile
root=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as d:
    exe=Path(d)/'mailbox'
    subprocess.run(['clang','-O2','-pthread',str(root/'tests/mailbox_host.c'),str(root/'src/ap_trampoline.S'),'-o',str(exe)],check=True)
    subprocess.run([str(exe)],check=True,timeout=30)
