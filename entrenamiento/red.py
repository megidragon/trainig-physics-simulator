"""Una red ya entrenada. Para usarla alcanza con NumPy: PyTorch solo hace falta al entrenar."""

import numpy as np


class Red:
    """Decide qué ordenar según lo que se siente. Es la parte de PPO que queda al terminar."""

    def __init__(self, tarea, capas, media, desvio, minimo, maximo):
        self.tarea = tarea
        # Pesos y sesgos de cada capa.
        self.capas = capas
        # Con qué se llevan los sentidos a una escala parecida entre sí.
        self.media, self.desvio = media, desvio
        # Entre qué órdenes se mueve cada motor.
        self.minimo, self.maximo = minimo, maximo

    def __call__(self, siente):
        """Una fila de órdenes por cada fila de sentidos."""
        x = np.clip((siente - self.media) / self.desvio, -10, 10)
        for pesos, sesgos in self.capas[:-1]:
            x = np.tanh(x @ pesos.T + sesgos)
        pesos, sesgos = self.capas[-1]
        return self.ordenes(x @ pesos.T + sesgos)

    def ordenes(self, salida):
        """De −1 a 1 al rango de cada motor, sin salirse."""
        medio, mitad = (self.maximo + self.minimo) / 2, (self.maximo - self.minimo) / 2
        return medio + mitad * np.clip(salida, -1, 1)

    def guardar(self, archivo):
        capas = {}
        for i, (pesos, sesgos) in enumerate(self.capas):
            capas |= {f"pesos_{i}": pesos, f"sesgos_{i}": sesgos}
        np.savez(
            archivo,
            tarea=self.tarea,
            media=self.media,
            desvio=self.desvio,
            minimo=self.minimo,
            maximo=self.maximo,
            **capas,
        )

    @classmethod
    def leer(cls, archivo):
        # Sin `allow_pickle`, un archivo ajeno solo puede traer números.
        with np.load(archivo) as datos:
            cuantas = sum(nombre.startswith("pesos_") for nombre in datos)
            return cls(
                str(datos["tarea"]),
                [(datos[f"pesos_{i}"], datos[f"sesgos_{i}"]) for i in range(cuantas)],
                *(datos[nombre] for nombre in ("media", "desvio", "minimo", "maximo")),
            )


def probar(red, tarea, mundos=1024, semilla=1_000_000, masa=None):
    """Un intento nuevo en cada mundo, sin explorar. Qué parte llega al final, y cuántas
    decisiones dura cada uno en promedio."""
    entorno = tarea.entorno(mundos, semilla, masa)
    siente = entorno.reset()
    sigue = np.ones(mundos, bool)
    llega, dura = np.zeros(mundos, bool), np.zeros(mundos)
    while sigue.any():
        siente, _, fracaso, corte, _ = entorno.step(red(siente), tarea.evaluar)
        dura += sigue
        llega |= sigue & corte
        sigue &= ~(fracaso | corte)
    return llega.mean(), dura.mean()
