"""Lo que promete el módulo a quien lo usa. Lo ejecuta tests/python.rs."""

import tempfile
import threading
import time
import unittest
from pathlib import Path

import numpy as np
import sim_py

CUADRUPEDO = "experimentos/05-cuadrupedo.toml"
LLEVAR = "experimentos/08-llevar.toml"


class Puente(unittest.TestCase):
    def test_usa_la_memoria_del_simulador(self):
        s = sim_py.Simulator(CUADRUPEDO)
        antes = s.observations
        copia = antes.copy()
        self.assertEqual((antes.dtype, len(antes)), (np.float32, s.worlds))
        # Si NumPy hubiera copiado, sería el dueño de los datos y no una vista de otros.
        self.assertFalse(antes.flags.owndata)
        self.assertTrue(antes.flags.c_contiguous and antes.flags.aligned and antes.flags.writeable)
        ahora = s.step()
        self.assertIs(ahora, s.observations)
        self.assertFalse(np.array_equal(ahora, copia))
        np.testing.assert_array_equal(antes, copia)
        # Los datos siguen vivos aunque el simulador ya no exista.
        copia = ahora.copy()
        del s
        np.testing.assert_array_equal(ahora, copia)

    def test_las_columnas_son_los_canales(self):
        canales = ["medida/tarea/altura", "cuerpo/cubo/posicion", "medida/tarea/mano"]
        canales += ["cuerpo/destino/posicion/z", "cuerpo/cubo/posicion/z"]
        s = sim_py.Simulator(LLEVAR, canales, worlds=3)
        self.assertEqual(list(s.columns), canales)
        self.assertEqual(s.observations.shape, (3, 7))
        todo = sim_py.Simulator(LLEVAR, worlds=3)
        self.assertFalse(any("-reads" in nombre for nombre in todo.columns))
        for nombre in ["medida/tarea/altura", "cuerpo/cubo/posicion", "medida/tarea/mano"]:
            igual = np.array_equal(
                s.observations[:, s.columns[nombre]], todo.observations[:, todo.columns[nombre]]
            )
            self.assertTrue(igual, nombre)
        altura, destino, cubo = (
            s.observations[:, s.columns[canales[i]]] for i in (0, 3, 4)
        )
        np.testing.assert_allclose(altura, cubo - destino, atol=1e-6)

    def test_no_se_pierde_ninguna_medida(self):
        # El medidor propio del módulo va por orden alfabético entre los del experimento.
        texto = Path(LLEVAR).read_text(encoding="utf-8").replace("../", f"{Path.cwd()}/")
        normal = sim_py.Simulator(LLEVAR, worlds=3)
        medidas = [nombre for nombre in normal.columns if nombre.startswith("medida/")]
        with tempfile.TemporaryDirectory() as carpeta:
            archivo = Path(carpeta, "guion.toml")
            otro = texto.replace("medidas.tarea", "medidas.-a").replace("medida/tarea", "medida/-a")
            archivo.write_text(otro, encoding="utf-8")
            s = sim_py.Simulator(archivo, worlds=3)
        self.assertEqual(
            [nombre for nombre in s.columns if nombre.startswith("medida/")],
            [nombre.replace("tarea", "-a") for nombre in medidas],
        )
        for nombre in medidas:
            np.testing.assert_array_equal(
                s.observations[:, s.columns[nombre.replace("tarea", "-a")]],
                normal.observations[:, normal.columns[nombre]],
            )

    def test_solo_medidas_o_nada(self):
        self.assertEqual(sim_py.Simulator(LLEVAR, ["medida/tarea/mano"]).step().shape, (1, 1))
        self.assertEqual(sim_py.Simulator(LLEVAR, []).step().shape, (1, 0))

    def test_las_ordenes_no_dependen_de_como_estan_guardadas(self):
        ordenes = np.random.default_rng(0).uniform(-0.5, 0.5, (16, 12)).astype(np.float32)
        resultados = [
            sim_py.Simulator(CUADRUPEDO).step(forma)
            for forma in (
                ordenes,
                np.asfortranarray(ordenes),
                np.repeat(ordenes, 2, axis=1)[:, ::2],
                ordenes.astype(np.float64),
                ordenes.tolist(),
            )
        ]
        for otro in resultados[1:]:
            np.testing.assert_array_equal(otro, resultados[0])

    def test_las_ordenes_siguen_hasta_cambiarlas(self):
        ordenes = np.full((16, 12), 0.3, np.float32)
        a, b = sim_py.Simulator(CUADRUPEDO, ticks=2), sim_py.Simulator(CUADRUPEDO, ticks=2)
        a.step(ordenes)
        b.step(ordenes)
        np.testing.assert_array_equal(a.step(), b.step(ordenes))
        self.assertEqual((a.tick, b.tick), (4, 4))

    def test_un_error_no_cambia_nada(self):
        s = sim_py.Simulator(CUADRUPEDO)
        ordenes = np.zeros((16, 12), np.float32)
        s.step(ordenes)
        antes = s.observations
        with self.assertRaisesRegex(ValueError, "16 mundos × 12 motores"):
            s.step(ordenes[:4])
        ordenes[3, 1] = np.nan
        with self.assertRaisesRegex(ValueError, "motor/cadera_di en el mundo 3"):
            s.step(ordenes)
        self.assertEqual(s.tick, 1)
        np.testing.assert_array_equal(s.observations, antes)
        otro = sim_py.Simulator(CUADRUPEDO)
        otro.step(np.zeros((16, 12)))
        np.testing.assert_array_equal(s.step(), otro.step())

    def test_los_errores_se_entienden(self):
        with self.assertRaisesRegex(ValueError, "-reads: no existe .*articulacion/cadera_di/angulo"):
            sim_py.Simulator(CUADRUPEDO, ["articulacion/cadera_du/angulo"])
        with self.assertRaisesRegex(ValueError, "Parecidos: medida/tarea/mano"):
            sim_py.Simulator(LLEVAR, ["medida/tarea/mamo"])
        with self.assertRaisesRegex(ValueError, "no se pudo leer nada.toml"):
            sim_py.Simulator("nada.toml")
        with self.assertRaisesRegex(ValueError, "al menos un tick"):
            sim_py.Simulator(CUADRUPEDO, ticks=0)

    def test_python_sigue_mientras_se_calcula(self):
        s = sim_py.Simulator(CUADRUPEDO, worlds=64, ticks=2000)
        empezo, termino = threading.Event(), threading.Event()

        def calcular():
            empezo.set()
            s.step()
            termino.set()

        hilo = threading.Thread(target=calcular)
        hilo.start()
        empezo.wait()
        vueltas = 0
        while not termino.is_set():
            time.sleep(0.001)
            vueltas += 1
        hilo.join()
        # Si el cálculo bloqueara a Python, habría a lo sumo un par de vueltas.
        self.assertGreater(vueltas, 10)


if __name__ == "__main__":
    unittest.main()
