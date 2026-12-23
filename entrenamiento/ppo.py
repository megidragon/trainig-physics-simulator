"""PPO: aprende probando, y corrige de a poco lo que decide.

Es el algoritmo de Schulman y otros (arXiv 1707.06347), con la ventaja generalizada de
arXiv 1506.02438. Aquí no hay nada de una tarea en particular.
"""

from dataclasses import dataclass

import numpy as np
import torch
from torch import nn

from red import Red


@dataclass(frozen=True)
class Ajustes:
    # Decisiones de cada mundo antes de corregir la red.
    tramo: int = 32
    # Cuántas veces se repasan, y en cuántos grupos.
    repasos: int = 5
    grupos: int = 4
    paso: float = 1e-3
    # Cuánto vale lo que llegará después. Con 0,99 se mira unas 100 decisiones adelante.
    futuro: float = 0.99
    suavizado: float = 0.95
    # Cuánto puede cambiar de una vez la probabilidad de una decisión.
    recorte: float = 0.2
    neuronas: int = 64


def ventajas(premio, vale, vale_final, fracaso, corte, futuro, suavizado):
    """Cuánto mejor salió cada decisión de lo que se esperaba. Las filas son el tiempo.

    `vale_final` es lo que se espera desde la última observación de cada transición, antes de
    que el mundo vuelva a empezar. Tras un fracaso no hay nada más que ganar. Tras un corte
    por tiempo sí lo había: tomarlo por un fracaso le enseñaría que acercarse a los 10
    segundos es malo.
    """
    sorpresa = premio + futuro * vale_final * ~fracaso - vale
    salida = np.zeros_like(premio)
    sigue = np.zeros_like(premio[0])
    for t in reversed(range(len(premio))):
        # Lo que pasó después de volver a empezar no es mérito de esta decisión.
        sigue = sorpresa[t] + futuro * suavizado * ~(fracaso[t] | corte[t]) * sigue
        salida[t] = sigue
    return salida


class Escala:
    """Media y desvío de todo lo que se sintió hasta ahora."""

    def __init__(self, columnas):
        self.media = np.zeros(columnas)
        self.varianza = np.ones(columnas)
        self.cuantos = 1e-4

    def sumar(self, datos):
        media, varianza, n = datos.mean(0), datos.var(0), len(datos)
        total = self.cuantos + n
        salto = media - self.media
        self.varianza = (
            self.varianza * self.cuantos + varianza * n + salto**2 * self.cuantos * n / total
        ) / total
        self.media = self.media + salto * n / total
        self.cuantos = total

    @property
    def desvio(self):
        return np.sqrt(self.varianza) + 1e-6

    def __call__(self, datos):
        x = np.clip((datos - self.media) / self.desvio, -10, 10)
        return torch.from_numpy(x.astype(np.float32))


def _perceptron(entran, neuronas, salen, ultima):
    capas = [nn.Linear(entran, neuronas), nn.Linear(neuronas, neuronas), nn.Linear(neuronas, salen)]
    for capa, ganancia in zip(capas, (2**0.5, 2**0.5, ultima)):
        nn.init.orthogonal_(capa.weight, ganancia)
        nn.init.zeros_(capa.bias)
    return nn.Sequential(capas[0], nn.Tanh(), capas[1], nn.Tanh(), capas[2])


class PPO:
    """Un entrenamiento: el entorno, la red que decide y la que estima cuánto se ganará."""

    def __init__(self, nombre, tarea, mundos, semilla, ajustes=Ajustes()):
        self.nombre, self.tarea, self.ajustes = nombre, tarea, ajustes
        # Antes que nada de PyTorch, para que sus hilos respeten el límite de CPU del simulador.
        self.entorno = tarea.entorno(mundos, semilla)
        self.siente = self.entorno.reset()
        limites = [par or (-1.0, 1.0) for par in self.entorno.motors.values()]
        self.minimo, self.maximo = np.array(limites, np.float32).T

        torch.manual_seed(semilla)
        self.azar = np.random.default_rng(semilla)
        entran, motores = self.siente.shape[1], len(limites)
        # Empieza decidiendo casi cero en todo, y explora alrededor.
        self.decide = _perceptron(entran, ajustes.neuronas, motores, 0.01)
        self.estima = _perceptron(entran, ajustes.neuronas, 1, 1.0)
        self.exploracion = nn.Parameter(torch.full((motores,), -0.7))
        self.parametros = [*self.decide.parameters(), *self.estima.parameters(), self.exploracion]
        self.optimizador = torch.optim.Adam(self.parametros, ajustes.paso)
        self.escala = Escala(entran)
        self.escala.sumar(self.siente)

    def red(self):
        """Lo aprendido hasta ahora, sin la exploración."""
        capas = [
            (capa.weight.detach().numpy().copy(), capa.bias.detach().numpy().copy())
            for capa in self.decide
            if isinstance(capa, nn.Linear)
        ]
        # En la precisión de los pesos: si no, NumPy calcularía todo con el doble de cifras.
        media, desvio = (v.astype(np.float32) for v in (self.escala.media, self.escala.desvio))
        return Red(self.nombre, capas, media, desvio, self.minimo, self.maximo)

    def iterar(self):
        """Prueba durante un tramo, y con lo que pasó corrige la red."""
        a = self.ajustes
        mundos = len(self.siente)
        red = self.red()
        sintio, hizo, final = [], [], []
        premio, fracaso, corte = [], [], []
        with torch.no_grad():
            desvio = self.exploracion.exp()
            for _ in range(a.tramo):
                x = self.escala(self.siente)
                centro = self.decide(x)
                accion = centro + desvio * torch.randn_like(centro)
                sintio.append(self.siente)
                hizo.append(accion)
                self.siente, *resultado, ultimo = self.entorno.step(
                    red.ordenes(accion.numpy()), self.tarea.evaluar
                )
                for lista, valor in zip((premio, fracaso, corte), resultado):
                    lista.append(valor)
                final.append(ultimo)

            sintio, final = np.concatenate(sintio), np.concatenate(final)
            x, hizo = self.escala(sintio), torch.cat(hizo)
            antes = self._probabilidad(x, hizo)
            forma = (a.tramo, mundos)
            vale = self.estima(x).numpy().reshape(forma)
            vale_final = self.estima(self.escala(final)).numpy().reshape(forma)
        # Con esta escala, lo que se espera ganar queda entre 0 y 1 si el premio también.
        ventaja = ventajas(
            np.stack(premio) * (1 - a.futuro),
            vale,
            vale_final,
            np.stack(fracaso),
            np.stack(corte),
            a.futuro,
            a.suavizado,
        ).astype(np.float32)
        meta = torch.from_numpy((ventaja + vale).ravel())
        ventaja = torch.from_numpy(ventaja.ravel())

        for _ in range(a.repasos):
            for grupo in np.array_split(self.azar.permutation(len(x)), a.grupos):
                grupo = torch.from_numpy(grupo)
                self._corregir(*(v[grupo] for v in (x, hizo, antes, ventaja, meta)))
        # Recién ahora, para que durante todo el tramo se sienta en la misma escala.
        self.escala.sumar(sintio)

    def _probabilidad(self, x, accion):
        reparto = torch.distributions.Normal(self.decide(x), self.exploracion.exp())
        return reparto.log_prob(accion).sum(1)

    def _corregir(self, x, accion, antes, ventaja, meta):
        a = self.ajustes
        ventaja = (ventaja - ventaja.mean()) / (ventaja.std() + 1e-8)
        cambio = (self._probabilidad(x, accion) - antes).exp()
        # Se queda con el peor de los dos casos: alejarse mucho de lo que probó no da premio.
        acotado = cambio.clamp(1 - a.recorte, 1 + a.recorte)
        perdida = -torch.min(cambio * ventaja, acotado * ventaja).mean()
        perdida = perdida + (self.estima(x)[:, 0] - meta).square().mean()
        self.optimizador.zero_grad()
        perdida.backward()
        nn.utils.clip_grad_norm_(self.parametros, 0.5)
        self.optimizador.step()
