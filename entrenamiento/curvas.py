"""Dibuja las curvas de runs/<tarea>/ en un SVG, una por semilla, y resume cada una.

    .venv/bin/python entrenamiento/curvas.py pendulo curvas.svg
"""

import argparse
import csv
from pathlib import Path

from tareas import RAIZ, TAREAS

FONDO, TINTA, APAGADO, REJA, LINEA = "#fcfcfb", "#0b0b0b", "#52514e", "#e1e0d9", "#2a78d6"
ANCHO, ALTO, PASO, IZQUIERDA, ARRIBA = 150, 130, 172, 44, 66


def leer(carpeta):
    with open(carpeta / "curva.csv", encoding="utf-8") as archivo:
        filas = [{k: float(v) for k, v in fila.items()} for fila in csv.DictReader(archivo)]
    # Resuelta: desde ahí, todas las pruebas llegan al final al menos 99 de cada 100 veces.
    resuelta = None
    for fila in filas:
        resuelta = (resuelta or fila) if fila["aciertos"] >= 0.99 else None
    return filas, resuelta


def dibujar(curvas, titulo, tope, unidad):
    """Una gráfica pequeña por semilla, todas con la misma escala."""
    ultimo = max(filas[-1]["decisiones"] for filas, _ in curvas.values())
    total = IZQUIERDA + PASO * len(curvas)
    alto = ARRIBA + ALTO + 46
    s = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {alto}" width="{total}" '
        f'height="{alto}" font-family="system-ui, sans-serif" font-size="11" fill="{APAGADO}">',
        f'<rect width="100%" height="100%" fill="{FONDO}"/>',
        f'<text x="{IZQUIERDA}" y="22" font-size="14" font-weight="600" fill="{TINTA}">'
        f"{titulo}</text>",
    ]
    for i, (semilla, (filas, resuelta)) in enumerate(curvas.items()):
        x0 = IZQUIERDA + i * PASO

        def punto(fila, x0=x0):
            x = x0 + ANCHO * fila["decisiones"] / ultimo
            return x, ARRIBA + ALTO * (1 - fila["duracion"] * unidad / tope)

        s.append(f'<text x="{x0}" y="{ARRIBA - 14}" fill="{TINTA}">Semilla {semilla}</text>')
        for parte in (0, 0.5, 1):
            y = ARRIBA + ALTO * (1 - parte)
            s.append(f'<line x1="{x0}" x2="{x0 + ANCHO}" y1="{y}" y2="{y}" stroke="{REJA}"/>')
            if i == 0:
                texto = f"{parte * tope:g} s"
                s.append(f'<text x="{x0 - 8}" y="{y + 4}" text-anchor="end">{texto}</text>')
        for parte, lado in ((0, "start"), (1, "end")):
            texto = f"{parte * ultimo / 1000:.0f} mil" if parte else "0"
            x, y = x0 + parte * ANCHO, ARRIBA + ALTO + 18
            s.append(f'<text x="{x}" y="{y}" text-anchor="{lado}">{texto}</text>')
        camino = " ".join("%.1f,%.1f" % punto(f) for f in filas)
        s.append(
            f'<polyline points="{camino}" fill="none" stroke="{LINEA}" stroke-width="2" '
            'stroke-linejoin="round"/>'
        )
        if resuelta:
            x, y = punto(resuelta)
            s.append(
                f'<circle cx="{x:.1f}" cy="{y:.1f}" r="5" fill="{LINEA}" stroke="{FONDO}" '
                'stroke-width="2"/>'
            )
    pie = "Decisiones durante el entrenamiento, sumando los mundos. "
    pie += "El punto marca cuándo quedó resuelto."
    s.append(f'<text x="{IZQUIERDA}" y="{alto - 8}">{pie}</text></svg>')
    return "\n".join(s) + "\n"


def main():
    opciones = argparse.ArgumentParser(description="Dibuja las curvas de una tarea")
    opciones.add_argument("tarea", choices=TAREAS)
    opciones.add_argument("svg", type=Path)
    opciones = opciones.parse_args()

    from sim_py import Simulator

    tarea = TAREAS[opciones.tarea]
    unidad = Simulator(RAIZ / tarea.experimento, [], worlds=1).dt * tarea.ticks
    carpetas = (RAIZ / "runs" / opciones.tarea).glob("semilla-*")
    semillas = sorted(int(carpeta.name.removeprefix("semilla-")) for carpeta in carpetas)
    curvas = {n: leer(RAIZ / "runs" / opciones.tarea / f"semilla-{n}") for n in semillas}
    titulo = "Cuánto tiempo sostiene el péndulo, según lo que entrenó"
    opciones.svg.write_text(dibujar(curvas, titulo, tarea.limite * unidad, unidad), encoding="utf-8")
    for semilla, (filas, resuelta) in curvas.items():
        cuando = "sin resolver"
        if resuelta:
            cuando = f"resuelta con {resuelta['decisiones']:.0f} decisiones"
            cuando += f" y {resuelta['segundos']:.1f} s"
        print(f"semilla {semilla}: {cuando}. Al terminar, {filas[-1]['aciertos']:.1%}")


if __name__ == "__main__":
    main()
