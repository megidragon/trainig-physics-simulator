"""Mueve cada experimento con órdenes al azar, y guarda las órdenes, lo sentido y el estado.

Lo ejecuta tests/python.rs, que repite lo mismo sin Python y compara.
"""

import sys
from pathlib import Path

import numpy as np
import sim_py

carpeta = Path(sys.argv[1])
mundos, pasos, ticks = map(int, sys.argv[2:])

# La ruta completa, como la otra parte: el estado incluye la de las mallas del modelo.
for archivo in sorted(Path("experimentos").resolve().glob("*.toml")):
    simulador = sim_py.Simulator(archivo, worlds=mundos, seed=7, ticks=ticks)
    azar = np.random.default_rng(1)
    limites = [limite or (-1, 1) for limite in simulador.motors.values()]
    bajo, alto = np.array(limites, np.float32).reshape(-1, 2).T
    ordenes, sentidos = [], []
    for _ in range(pasos):
        sentidos.append(simulador.observations)
        ordenes.append(azar.uniform(bajo, alto, (mundos, len(limites))).astype(np.float32))
        simulador.step(ordenes[-1])
    # El nombre del estado identifica también a los otros dos archivos.
    nombre = archivo.stem
    np.array(ordenes).tofile(carpeta / f"{nombre}.ordenes")
    np.array(sentidos).tofile(carpeta / f"{nombre}.sentidos")
    simulador.save(nombre, carpeta)
