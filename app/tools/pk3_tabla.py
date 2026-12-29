"""Genera src/pk3_table.rs con la tabla del PICkit 3 de MPLAB X (PICKIT3.jar > pk3.pk3).

Uso: python tools/pk3_tabla.py "<MPLABX>/mplab_platform/mplablibs/modules/ext/PICKIT3.jar"
Solo entran los tipos cuyo protocolo está capturado: 5 (PIC18F), 7 (gama media) y 9 (Enhanced).
"""
import re
import sys
import zipfile

TYPES = ("5", "7", "9")
# MPLAB envió 34 al leer un 16F1829 y su tabla dice 22: manda la captura.
CAPTURED = {"16F1829": {"debuggeralgorithm": "34"}}

text = zipfile.ZipFile(sys.argv[1]).read("pk3.pk3").decode("latin-1")
rows = []
for name, body in re.findall(r'<pk3:device pk3:name="PIC([^"]+)">(.*?)</pk3:device>', text, re.S):
    values = dict(re.findall(r'pk3:(\w+)="([^"]*)"', body))
    values.update(CAPTURED.get(name, {}))
    if values.get("algorithmtype") in TYPES:
        keys = ("algorithmtype", "erasealg", "debuggeralgorithm", "minoralgorithm")
        rows.append(" ".join([name] + [values.get(k) or "0" for k in keys]))
rows.sort()

lines, line = [], ""
for row in rows:
    if line and len(line) + len(row) > 116:
        lines.append(line)
        line = ""
    line += row + "; "
lines.append(line)
header = (
    "//! Generado por `tools/pk3_tabla.py` desde MPLAB X: no editar a mano.\n"
    "//! Por chip: tipo de algoritmo (familia de firmware del PICkit 3), borrado, depuración y menor.\n\n"
    'pub const CHIPS: &str = "\n'
)
with open("src/pk3_table.rs", "w", encoding="utf-8", newline="\n") as out:
    out.write(header + "\n".join(l.rstrip() for l in lines) + '\n";\n')
print(len(rows), "chips")
