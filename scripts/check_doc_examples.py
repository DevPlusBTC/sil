#!/usr/bin/env python3
"""Verifica los bloques ``lisp`` ejecutables de la documentación.

Uso:
    python3 scripts/check_doc_examples.py
    SILC_BIN=/ruta/a/silc python3 scripts/check_doc_examples.py

Marcadores (comentario HTML inmediatamente antes del bloque):
    <!-- doc-example: skip: motivo -->          no ejecutar (plantilla o fragmento)
    <!-- doc-example: requires-smt: motivo -->  omitir: necesita CLI con --features smt
    <!-- doc-example: expect-failure: motivo -->el bloque es un ejemplo inválido documentado

Sin marcador, el bloque debe pasar `silc check`. El script falla si un bloque
cambia de comportamiento sin actualizar su marcador.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXCLUDED = (".git", "target", "node_modules", ".agents", "graphify-out")
FENCE = re.compile(r"```lisp\r?\n([\s\S]*?)```")
MARKER = re.compile(r"<!--\s*doc-example:\s*([\w-]+)\s*:", re.IGNORECASE)


def markdown_files():
    for path in ROOT.rglob("*.md"):
        if any(part in EXCLUDED for part in path.parts):
            continue
        yield path


def marker_before(text: str, start: int) -> str:
    lines = text[:start].splitlines()
    for line in reversed(lines[-3:]):
        found = MARKER.search(line)
        if found:
            return found.group(1).lower()
    return ""


def main() -> int:
    binary = Path(os.environ.get("SILC_BIN", ROOT / "silc-core" / "target" / "debug" / "silc"))
    if os.name == "nt" and not binary.suffix:
        binary = binary.with_suffix(".exe")
    if not binary.is_file():
        print(f"ERROR: no existe el binario {binary}")
        return 2

    checked = skipped = expected_fail = 0
    failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="sil-doc-examples-") as tmp:
        for doc in markdown_files():
            text = doc.read_text(encoding="utf-8")
            for index, match in enumerate(FENCE.finditer(text), start=1):
                code = match.group(1).strip()
                if not code.startswith("(task "):
                    continue
                mode = marker_before(text, match.start())
                if mode == "skip":
                    skipped += 1
                    continue
                if mode == "requires-smt":
                    skipped += 1
                    continue
                source = Path(tmp) / f"{doc.stem}_{index}.sexp"
                source.write_text(code + "\n", encoding="utf-8")
                result = subprocess.run(
                    [str(binary), "check", str(source)],
                    capture_output=True,
                    text=True,
                )
                if mode == "expect-failure":
                    expected_fail += 1
                    if result.returncode == 0:
                        failures.append(f"{doc.relative_to(ROOT)}#{index}: debería fallar y pasó")
                    continue
                checked += 1
                if result.returncode != 0:
                    detail = (result.stderr or result.stdout).strip().splitlines()
                    failures.append(
                        f"{doc.relative_to(ROOT)}#{index}: {detail[-1] if detail else 'sin salida'}"
                    )

    print(f"OK={checked} SKIP={skipped} EXPECT_FAILURE={expected_fail} FAIL={len(failures)}")
    for failure in failures:
        print("FALLO:", failure)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
