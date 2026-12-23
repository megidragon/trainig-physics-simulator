"""Mueve el cuerpo del simulador con una red entrenada, para verla en el panel.

    .venv/bin/python entrenamiento/mostrar.py [red.npz] [--puerto 8765]

Con esto en marcha se inicia «Péndulo en equilibrio». No necesita PyTorch. El protocolo está
en docs/cerebros.md.
"""

import argparse
import json
import socketserver

import numpy as np

from red import Red
from tareas import RAIZ


class Conexion(socketserver.StreamRequestHandler):
    def handle(self):
        print("Cuerpo conectado", flush=True)
        t_ms = 0
        # Una línea por pedido y una por respuesta.
        for linea in self.rfile:
            mensaje = json.loads(linea)
            tipo = mensaje.get("tipo")
            if tipo == "hola":
                respuesta = {"tipo": "manifiesto", "interfaz": "cerebro", "version": 1}
            elif tipo == "paso":
                t_ms += mensaje["dt_ms"]
                siente = np.array([mensaje["obs"]["siente"]], np.float32)
                ordenes = self.server.red(siente)[0].tolist()
                respuesta = {"tipo": "accion", "t_ms": t_ms, "ordenes": ordenes}
            elif tipo in ("guardar", "adios"):
                # Esta red no recuerda nada: decide solo con lo que siente en cada turno.
                respuesta = {"tipo": "ok"}
            else:
                respuesta = {"tipo": "error", "mensaje": f"esta red no sabe «{tipo}»"}
            self.wfile.write(json.dumps(respuesta).encode() + b"\n")
        print("Cuerpo desconectado", flush=True)


def main():
    opciones = argparse.ArgumentParser(description="Mueve un cuerpo con una red entrenada")
    opciones.add_argument("red", nargs="?", default=RAIZ / "entrenamiento/redes/pendulo.npz")
    opciones.add_argument("--puerto", type=int, default=8765)
    opciones = opciones.parse_args()
    socketserver.TCPServer.allow_reuse_address = True
    with socketserver.TCPServer(("127.0.0.1", opciones.puerto), Conexion) as servidor:
        servidor.red = Red.leer(opciones.red)
        puerto = servidor.server_address[1]
        print(f"Red de «{servidor.red.tarea}» en 127.0.0.1:{puerto}", flush=True)
        try:
            servidor.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
