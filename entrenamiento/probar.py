"""Cuántas veces llega al final una red entrenada, y qué pasa si el cuerpo pesa otra cosa.

    .venv/bin/python entrenamiento/probar.py runs/pendulo/semilla-1/red.npz

No necesita PyTorch.
"""

import argparse

from red import Red, probar
from tareas import RAIZ, TAREAS


def main():
    opciones = argparse.ArgumentParser(description="Prueba una red ya entrenada")
    opciones.add_argument("red", nargs="?", default=RAIZ / "entrenamiento/redes/pendulo.npz")
    opciones.add_argument("--mundos", type=int, default=1024)
    opciones = opciones.parse_args()

    red = Red.leer(opciones.red)
    tarea = TAREAS[red.tarea]
    aciertos, _ = probar(red, tarea, opciones.mundos)
    print(f"{red.tarea}: llega al final en el {aciertos:.1%} de {opciones.mundos} intentos")
    for masa in (0.25, 0.5, 2.0, 4.0):
        aciertos, _ = probar(red, tarea, opciones.mundos, masa=masa)
        print(f"  con la masa multiplicada por {masa}: {aciertos:.1%}")


if __name__ == "__main__":
    main()
