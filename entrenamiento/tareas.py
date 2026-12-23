"""Qué se le pide a cada cuerpo: con qué siente, qué se premia y cuándo fracasó.

Para enseñar otra cosa se escribe otra `Tarea` y se agrega a `TAREAS`. El resto no cambia.
"""

from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

import numpy as np

RAIZ = Path(__file__).resolve().parent.parent


@dataclass(frozen=True)
class Tarea:
    experimento: str
    # Canales del simulador que siente la red, en el orden de las columnas.
    siente: tuple[str, ...]
    # Recibe una fila por mundo y devuelve el premio y si fracasó.
    evaluar: Callable[[np.ndarray], tuple[np.ndarray, np.ndarray]]
    # Ticks de física por cada decisión.
    ticks: int
    # Decisiones por intento. Llegar al final no es un fracaso.
    limite: int
    # Entre cuánto y cuánto se multiplica la masa del cuerpo, distinta en cada mundo.
    masa: tuple[float, float] = (1.0, 1.0)

    def entorno(self, mundos, semilla, masa=None):
        """Muchos mundos con esta tarea. `masa` fija la de todos."""
        # Se importa aquí para que las redes se puedan leer sin el simulador.
        from sim_py import Environment

        sorteo = np.random.default_rng(semilla)
        masas = sorteo.uniform(*self.masa, mundos) if masa is None else np.full(mundos, masa)
        return Environment(
            RAIZ / self.experimento,
            list(self.siente),
            worlds=mundos,
            seed=semilla,
            ticks=self.ticks,
            limit=self.limite,
            mass=masas,
        )


def _equilibrio(x):
    recorrido, angulo = x[:, 0], x[:, 2]
    # El riel termina a 1,3 m. Con más de 0,4 rad ya no se recupera.
    fracaso = (np.abs(angulo) > 0.4) | (np.abs(recorrido) > 1.2)
    # Un punto por seguir en pie, y algo menos si se aleja del centro.
    return 1 - 0.5 * (recorrido / 1.2) ** 2, fracaso


TAREAS = {
    # Sostener el péndulo hacia arriba durante 10 segundos, empujando solo el carro.
    "pendulo": Tarea(
        experimento="experimentos/13-carro.toml",
        siente=(
            "articulacion/recorrido/angulo",
            "articulacion/recorrido/velocidad",
            "articulacion/giro/angulo",
            "articulacion/giro/velocidad",
        ),
        evaluar=_equilibrio,
        ticks=10,
        limite=500,
        masa=(0.8, 1.2),
    ),
}
