"""Lo que promete el entrenador. Lo ejecuta también crates/sim-py/tests/python.rs.

    .venv/bin/python entrenamiento/pruebas.py

Sin PyTorch se saltan las que lo necesitan.
"""

import json
import socket
import tempfile
import threading
import unittest
from pathlib import Path

import numpy as np

import mostrar
from red import Red, probar
from tareas import RAIZ, TAREAS

try:
    import torch

    from ppo import PPO, Escala, ventajas
except ModuleNotFoundError:
    torch = None

INCLUIDA = RAIZ / "entrenamiento/redes/pendulo.npz"


class Redes(unittest.TestCase):
    def test_la_incluida_sostiene_el_pendulo(self):
        aciertos, dura = probar(Red.leer(INCLUIDA), TAREAS["pendulo"], mundos=256)
        self.assertGreater(aciertos, 0.99)
        self.assertGreater(dura, 495)

    def test_sin_red_se_cae(self):
        quieta = Red.leer(INCLUIDA)
        quieta.capas = [(0 * pesos, 0 * sesgos) for pesos, sesgos in quieta.capas]
        aciertos, dura = probar(quieta, TAREAS["pendulo"], mundos=64)
        self.assertEqual(aciertos, 0)
        # Un segundo y algo.
        self.assertTrue(40 < dura < 80, dura)

    def test_guardar_y_leer(self):
        red = Red.leer(INCLUIDA)
        siente = np.random.default_rng(0).normal(size=(50, 4)).astype(np.float32)
        with tempfile.TemporaryDirectory() as carpeta:
            red.guardar(Path(carpeta, "red.npz"))
            otra = Red.leer(Path(carpeta, "red.npz"))
        self.assertEqual(otra.tarea, "pendulo")
        np.testing.assert_array_equal(red(siente), otra(siente))
        self.assertEqual(red(siente).dtype, np.float32)

    def test_las_ordenes_no_se_salen_del_rango(self):
        red = Red("x", [(np.eye(2), np.zeros(2))], 0, 1, np.array([-1, 0]), np.array([1, 5]))
        ordenes = red(np.array([[9, 9], [-9, -9], [0, 0]]))
        np.testing.assert_array_equal(ordenes, [[1, 5], [-1, 0], [0, 2.5]])

    def test_responde_como_un_cerebro(self):
        with mostrar.socketserver.TCPServer(("127.0.0.1", 0), mostrar.Conexion) as servidor:
            servidor.red = Red.leer(INCLUIDA)
            threading.Thread(target=servidor.serve_forever, daemon=True).start()
            with (
                socket.create_connection(servidor.server_address) as conexion,
                conexion.makefile("rw", encoding="utf-8") as canal,
            ):

                def pedir(**mensaje):
                    canal.write(json.dumps(mensaje) + "\n")
                    canal.flush()
                    return json.loads(canal.readline())

                self.assertEqual(pedir(tipo="hola")["interfaz"], "cerebro")
                siente = [0.1, 0.0, -0.05, 0.2]
                respuesta = pedir(tipo="paso", dt_ms=20, obs={"siente": siente})
                self.assertEqual(respuesta["t_ms"], 20)
                esperado = servidor.red(np.array([siente], np.float32))[0]
                np.testing.assert_array_equal(np.float32(respuesta["ordenes"]), esperado)
                self.assertEqual(pedir(tipo="guardar", nombre="x"), {"tipo": "ok"})
            servidor.shutdown()


@unittest.skipIf(torch is None, "hace falta PyTorch")
class Aprender(unittest.TestCase):
    def setUp(self):
        torch.set_num_threads(1)

    def test_un_corte_no_es_un_fracaso(self):
        """Contra la suma directa de las sorpresas, con un fracaso y un corte en el medio."""
        sorteo = np.random.default_rng(3)
        pasos, mundos, futuro, suavizado = 12, 4, 0.9, 0.8
        premio, vale, vale_final = sorteo.normal(size=(3, pasos, mundos))
        fracaso, corte = np.zeros((2, pasos, mundos), bool)
        fracaso[5, 1] = corte[5, 2] = fracaso[8, 3] = corte[3, 3] = True
        salida = ventajas(premio, vale, vale_final, fracaso, corte, futuro, suavizado)
        for m in range(mundos):
            for t in range(pasos):
                suma, peso = 0.0, 1.0
                for k in range(t, pasos):
                    queda = 0 if fracaso[k, m] else futuro * vale_final[k, m]
                    suma += peso * (premio[k, m] + queda - vale[k, m])
                    if fracaso[k, m] or corte[k, m]:
                        break
                    peso *= futuro * suavizado
                self.assertAlmostEqual(salida[t, m], suma)

    def test_la_escala_no_depende_de_como_llegan_los_datos(self):
        datos = np.random.default_rng(1).normal([5, -2], [3, 0.1], (1000, 2))
        escala = Escala(2)
        for parte in np.array_split(datos, 7):
            escala.sumar(parte)
        np.testing.assert_allclose(escala.media, datos.mean(0), atol=1e-4)
        np.testing.assert_allclose(escala.desvio, datos.std(0), rtol=1e-3)

    def test_la_red_guardada_decide_lo_mismo(self):
        ppo = PPO("pendulo", TAREAS["pendulo"], mundos=64, semilla=1)
        ppo.iterar()
        siente = np.random.default_rng(0).normal(0, 0.1, (100, 4)).astype(np.float32)
        with torch.no_grad():
            esperado = ppo.decide(ppo.escala(siente)).numpy().clip(-1, 1)
        np.testing.assert_allclose(ppo.red()(siente), esperado, atol=1e-5)

    def test_aprende_y_se_repite(self):
        def entrenar(iteraciones):
            ppo = PPO("pendulo", TAREAS["pendulo"], mundos=256, semilla=1)
            for _ in range(iteraciones):
                ppo.iterar()
            return ppo.red()

        for a, b in zip(entrenar(3).capas, entrenar(3).capas):
            np.testing.assert_array_equal(a[0], b[0])
            np.testing.assert_array_equal(a[1], b[1])
        self.assertGreater(probar(entrenar(40), TAREAS["pendulo"], mundos=256)[0], 0.95)


if __name__ == "__main__":
    unittest.main()
