#!/usr/bin/env python3
"""Compila y EJECUTA el C emitido, comparando stdout con un golden file.

Cada ``examples/sexp/expected/<nombre>.stdout`` es la salida esperada de
``examples/sexp/<nombre>.sexp``. A diferencia del gate actual (-fsyntax-only),
esto detecta regresiones de comportamiento en el C generado.

Variables:
    SILC_BIN     ruta al binario silc (por defecto silc-core/target/debug/silc)
    CC           compilador C (por defecto: cc, gcc o clang)
    SIL_CFLAGS   flags C (por defecto: -std=c99 -Wall -Wextra -Werror)
"""

from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXAMPLES = ROOT / "examples" / "sexp"
EXPECTED = EXAMPLES / "expected"


def find_binary() -> Path:
    custom = os.environ.get("SILC_BIN")
    if custom:
        return Path(custom)
    candidate = ROOT / "silc-core" / "target" / "debug" / "silc"
    if os.name == "nt":
        candidate = candidate.with_suffix(".exe")
    return candidate


def find_compiler() -> str:
    custom = os.environ.get("CC")
    if custom:
        return custom
    for name in ("cc", "gcc", "clang"):
        found = shutil.which(name)
        if found:
            return found
    if os.name == "nt":
        for fallback in (
            Path(os.environ.get("ProgramFiles", "")) / "LLVM/bin/clang.exe",
            Path(os.environ.get("ProgramFiles(x86)", "")) / "LLVM/bin/clang.exe",
        ):
            if fallback.is_file():
                return str(fallback)
    raise RuntimeError("no se encontró compilador C (define CC)")


def cflags_for_platform() -> list[str]:
    base = ["-std=c99", "-Wall", "-Wextra", "-Werror"]
    if os.name == "nt":
        base.append("-D_CRT_SECURE_NO_WARNINGS")
    return base


def normalize(text: str) -> str:
    return text.replace("\r\n", "\n")


def main() -> int:
    binary = find_binary()
    if not binary.is_file():
        print(f"ERROR: no existe el binario {binary}")
        return 2
    compiler = find_compiler()
    flags = os.environ.get("SIL_CFLAGS")
    if flags:
        flags = flags.split()
    else:
        flags = cflags_for_platform()

    goldens = sorted(EXPECTED.glob("*.stdout"))
    if not goldens:
        print("ERROR: no hay golden files en examples/sexp/expected")
        return 2

    failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="sil-generated-c-") as tmp:
        for golden in goldens:
            source = EXAMPLES / f"{golden.stem}.sexp"
            if not source.is_file():
                failures.append(f"{golden.name}: falta {source.name}")
                continue
            c_file = Path(tmp) / f"{golden.stem}.c"
            exe = Path(tmp) / (golden.stem + (".exe" if os.name == "nt" else ""))

            built = subprocess.run(
                [str(binary), "build", str(source), "--target", "c99", "-o", str(c_file)],
                capture_output=True,
                text=True,
            )
            if built.returncode != 0:
                failures.append(f"{golden.stem}: silc build falló")
                continue

            sil_rt = ROOT / "silc-core" / "sil-rt"
            compiled = subprocess.run(
                [
                    compiler,
                    *flags,
                    str(c_file),
                    str(sil_rt / "src" / "fiber.c"),
                    "-I" + str(sil_rt / "include"),
                    "-o",
                    str(exe),
                ],
                capture_output=True,
                text=True,
            )
            if compiled.returncode != 0:
                detail = (compiled.stderr or compiled.stdout).strip().splitlines()
                failures.append(f"{golden.stem}: C no compila: {detail[-1] if detail else '?'}")
                continue

            ran = subprocess.run(
                [str(exe)], capture_output=True, text=True, timeout=30, cwd=tmp
            )
            if ran.returncode != 0:
                failures.append(f"{golden.stem}: ejecución exit={ran.returncode}")
                continue

            want = normalize(golden.read_text(encoding="utf-8"))
            got = normalize(ran.stdout)
            if got != want:
                failures.append(f"{golden.stem}: stdout esperado {want!r}, obtenido {got!r}")
            else:
                print(f"OK: {golden.stem} -> stdout {got!r}")

    print(f"CASOS={len(goldens)} FALLOS={len(failures)}")
    for failure in failures:
        print("FALLO:", failure)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
