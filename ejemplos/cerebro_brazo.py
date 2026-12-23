"""Un cerebro que lleva el cubo a la bandeja, para «Llevar un cubo».

No aprende: sigue una lista de posturas que ya conoce. Demuestra que la tarea se puede hacer
con lo que siente y mueve ese cuerpo, y muestra cómo es un intento que sale bien. No ve el
cubo: siente sus articulaciones y sabe de antemano dónde suele estar.

    python3 ejemplos/cerebro_brazo.py [--puerto 8765] [--demora-ms 0]
"""

import math

from cerebro_minimo import Cerebro, servir

# Rango de cada articulación en el modelo, en grados: el cerebro los siente de -1 a 1.
RANGOS = {"hombro": (-45, 150), "codo": (0, 145), "muneca": (-60, 95), "dedos_mano": (-35, 80)}
# Largo del brazo, del antebrazo y de la mano hasta el centro del agarre, en metros.
BRAZO, ANTEBRAZO, MANO = 0.30, 0.26, 0.115
CUBO, BANDEJA = 0.25, 0.40
# Par de los dedos.
ABIERTA, CERRADA = -0.5, 1.0

# Segundos que dura cada paso, a dónde va el agarre medido desde el hombro (adelante y
# arriba), y los dedos.
INICIO = (CUBO, -0.40)
PASOS = [
    (0.8, CUBO, -0.515, ABIERTA),
    (0.5, CUBO, -0.515, CERRADA),
    (0.8, CUBO, -0.40, CERRADA),
    (1.0, BANDEJA, -0.40, CERRADA),
    (0.6, BANDEJA, -0.47, CERRADA),
    (0.4, BANDEJA, -0.47, ABIERTA),
    (0.8, BANDEJA, -0.40, ABIERTA),
    (1.0, CUBO, -0.40, ABIERTA),
]
# Cuánto corrige por la diferencia con la meta, y por la diferencia acumulada. Es suave a
# propósito: la respuesta llega un turno tarde, y corregir más fuerte lo haría temblar.
CORRIGE = {"hombro": (1.5, 3.0), "codo": (0.8, 2.0), "muneca": (0.8, 2.0)}
# Par máximo de cada motor, en N·m.
FUERZA = {"hombro": 60, "codo": 35, "muneca": 8}


def postura(x, z):
    """Ángulos, en radianes, que llevan el agarre a ese lugar con la mano hacia abajo."""
    z += MANO
    lejos = min(math.hypot(x, z), BRAZO + ANTEBRAZO - 0.001)
    coseno = (lejos**2 - BRAZO**2 - ANTEBRAZO**2) / (2 * BRAZO * ANTEBRAZO)
    codo = math.acos(coseno)
    hombro = math.atan2(x, -z) - math.atan2(
        ANTEBRAZO * math.sin(codo), BRAZO + ANTEBRAZO * math.cos(codo)
    )
    # Con la mano hacia abajo, la muñeca deshace lo que giraron las otras dos.
    return {"hombro": hombro, "codo": codo, "muneca": hombro + codo}


def peso(angulos):
    """Par, en N·m, que sostiene el brazo quieto en esa postura."""
    brazo = math.sin(angulos["hombro"])
    antebrazo = math.sin(angulos["hombro"] + angulos["codo"])
    mano = math.sin(angulos["hombro"] + angulos["codo"] - angulos["muneca"])
    # Pesan 2, 1,2 y 0,5 kg.
    muneca = 9.81 * 0.5 * 0.05 * mano
    codo = 9.81 * (1.2 * 0.115 + 0.5 * ANTEBRAZO) * antebrazo + muneca
    hombro = 9.81 * (2 * 0.15 + 1.7 * BRAZO) * brazo + codo
    return {"hombro": hombro, "codo": codo, "muneca": -muneca}


class CerebroBrazo(Cerebro):
    def __init__(self):
        super().__init__()
        self.empezar()

    def empezar(self):
        """Olvida el intento anterior."""
        self.desde_ms = self.t_ms
        self.acumulado = dict.fromkeys(CORRIGE, 0.0)

    def responder(self, mensaje):
        # El simulador avisa cada vez que el cuerpo vuelve a la postura inicial.
        if mensaje.get("empieza"):
            self.empezar()
        return super().responder(mensaje)

    def meta(self, segundos):
        """Dónde debería estar el agarre en ese momento, y cómo los dedos."""
        antes = INICIO
        for duracion, x, z, dedos in PASOS:
            if segundos < duracion:
                parte = segundos / duracion
                # Arranca y frena suave.
                parte = parte * parte * (3 - 2 * parte)
                return antes[0] + parte * (x - antes[0]), antes[1] + parte * (z - antes[1]), dedos
            segundos -= duracion
            antes = (x, z)
        return x, z, dedos

    def paso(self, dt_ms, obs):
        siente = {nombre: obs["articulaciones"][f"{nombre}_D"] for nombre in RANGOS}
        x, z, dedos = self.meta((self.t_ms - self.desde_ms) / 1000)
        self.t_ms += dt_ms
        accion = {}
        angulos = postura(x, z)
        for nombre, sosten in peso(angulos).items():
            bajo, alto = RANGOS[nombre]
            meta = 2 * (math.degrees(angulos[nombre]) - bajo) / (alto - bajo) - 1
            falta = meta - siente[nombre]["angulo"]
            self.acumulado[nombre] += falta * dt_ms / 1000
            ahora, siempre = CORRIGE[nombre]
            par = sosten / FUERZA[nombre] + ahora * falta + siempre * self.acumulado[nombre]
            accion[f"{nombre}_D"] = {"par": max(-1.0, min(1.0, par))}
        accion["dedos_mano_D"] = {"par": dedos}
        return {"tipo": "accion", "t_ms": self.t_ms, "articulaciones": accion}


if __name__ == "__main__":
    servir(CerebroBrazo(), "Un cerebro que lleva el cubo a la bandeja")
