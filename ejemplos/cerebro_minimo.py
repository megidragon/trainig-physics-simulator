"""Un cerebro mínimo, para probar la conexión y como punto de partida para el suyo.

No aprende ni decide: mueve brazos y piernas con un ritmo fijo, y corrige cada articulación
según el ángulo que siente. Solo usa la biblioteca estándar de Python.

    python3 ejemplos/cerebro_minimo.py [--puerto 8765] [--demora-ms 0]

El protocolo está explicado en docs/cerebros.md.
"""

import argparse
import json
import math
import socketserver
import time

# Ángulo central, cuánto se mueve, y desfase en vueltas. En la escala del cerebro: de -1 a 1,
# y positivo es flexión.
RITMO = {
    "hombro": (0.2, 0.5, 0.0),
    "codo": (0.2, 0.3, 0.1),
    "tronco": (-0.4, 0.0, 0.0),
    "cadera": (-0.3, 0.35, 0.5),
    "rodilla": (-0.4, 0.4, 0.4),
    "tobillo": (0.0, 0.2, 0.2),
}
SEGUNDOS_POR_CICLO = 2.0


class Cerebro:
    def __init__(self):
        self.t_ms = 0

    def paso(self, dt_ms, obs):
        """Vive `dt_ms` con lo que siente el cuerpo y devuelve lo que mueve."""
        self.t_ms += dt_ms
        fase = self.t_ms / 1000 / SEGUNDOS_POR_CICLO
        accion = {}
        for nombre, siente in obs.get("articulaciones", {}).items():
            segmento, lado = nombre.rsplit("_", 1)
            centro, amplitud, desfase = RITMO[segmento]
            # Los dos lados se alternan.
            vueltas = fase + desfase + (0.5 if lado == "I" else 0.0)
            meta = centro + amplitud * math.sin(2 * math.pi * vueltas)
            par = 1.5 * (meta - siente["angulo"]) - 0.15 * siente["velocidad"]
            accion[nombre] = {"par": max(-1.0, min(1.0, par))}
        return {"tipo": "accion", "t_ms": self.t_ms, "articulaciones": accion}

    def responder(self, mensaje):
        tipo = mensaje.get("tipo")
        if tipo == "hola":
            return {"tipo": "manifiesto", "interfaz": "cerebro", "version": 1}
        if tipo == "paso":
            return self.paso(mensaje["dt_ms"], mensaje["obs"])
        if tipo == "adios":
            return {"tipo": "ok"}
        return {"tipo": "error", "mensaje": f"este cerebro no sabe «{tipo}»"}


class Conexion(socketserver.StreamRequestHandler):
    def handle(self):
        print("Cuerpo conectado", flush=True)
        # Una línea por pedido y una por respuesta.
        for linea in self.rfile:
            try:
                respuesta = self.server.cerebro.responder(json.loads(linea))
            except Exception as error:
                respuesta = {"tipo": "error", "mensaje": f"{type(error).__name__}: {error}"}
            time.sleep(self.server.demora)
            self.wfile.write(json.dumps(respuesta).encode() + b"\n")
        print("Cuerpo desconectado", flush=True)


def servir(cerebro, descripcion):
    """Pone a escuchar a un cerebro, con las opciones de la línea de comandos."""
    opciones = argparse.ArgumentParser(description=descripcion)
    opciones.add_argument("--puerto", type=int, default=8765)
    opciones.add_argument("--demora-ms", type=float, default=0, help="simula un cerebro lento")
    opciones = opciones.parse_args()
    socketserver.TCPServer.allow_reuse_address = True
    with socketserver.TCPServer(("127.0.0.1", opciones.puerto), Conexion) as servidor:
        servidor.cerebro = cerebro
        servidor.demora = opciones.demora_ms / 1000
        print(f"Cerebro en 127.0.0.1:{servidor.server_address[1]}", flush=True)
        try:
            servidor.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    servir(Cerebro(), "Un cerebro mínimo para el simulador")
