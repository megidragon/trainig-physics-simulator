"""Enseña una tarea a una red. Guarda la red y su curva en runs/<tarea>/semilla-<n>/.

    .venv/bin/python entrenamiento/entrenar.py pendulo --semilla 1
"""

import argparse
import csv
import time

import torch

from ppo import PPO
from red import probar
from tareas import RAIZ, TAREAS

# Cada cuántas iteraciones se prueba la red sin explorar.
CADA = 2


def main():
    opciones = argparse.ArgumentParser(description="Enseña una tarea a una red")
    opciones.add_argument("tarea", choices=TAREAS)
    opciones.add_argument("--semilla", type=int, default=1)
    opciones.add_argument("--mundos", type=int, default=256)
    opciones.add_argument("--iteraciones", type=int, default=80)
    opciones.add_argument("--hilos", type=int, default=1, help="para PyTorch, no para la física")
    opciones = opciones.parse_args()

    tarea = TAREAS[opciones.tarea]
    carpeta = RAIZ / "runs" / opciones.tarea / f"semilla-{opciones.semilla}"
    carpeta.mkdir(parents=True, exist_ok=True)
    # Con redes pequeñas, repartir cada cuenta entre varios hilos cuesta más de lo que ahorra.
    torch.set_num_threads(opciones.hilos)
    ppo = PPO(opciones.tarea, tarea, opciones.mundos, opciones.semilla)
    decisiones, segundos = 0, 0.0
    with open(carpeta / "curva.csv", "w", newline="", encoding="utf-8") as archivo:
        curva = csv.writer(archivo)
        curva.writerow(["decisiones", "segundos", "duracion", "aciertos"])
        for i in range(1, opciones.iteraciones + 1):
            empezo = time.perf_counter()
            ppo.iterar()
            # Lo que tarda en probarse no cuenta como entrenamiento.
            segundos += time.perf_counter() - empezo
            decisiones += opciones.mundos * ppo.ajustes.tramo
            if i % CADA and i != opciones.iteraciones:
                continue
            aciertos, duracion = probar(ppo.red(), tarea, mundos=256)
            curva.writerow([decisiones, round(segundos, 2), round(duracion, 1), aciertos])
            print(
                f"{decisiones:>9} decisiones, {segundos:5.1f} s: "
                f"dura {duracion:.0f} de {tarea.limite}, llega al final {aciertos:.1%}",
                flush=True,
            )
    ppo.red().guardar(carpeta / "red.npz")
    print(f"guardada en {carpeta.relative_to(RAIZ) / 'red.npz'}")


if __name__ == "__main__":
    main()
