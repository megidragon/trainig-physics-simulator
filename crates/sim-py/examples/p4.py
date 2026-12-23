"""Prueba P4: qué parte de un paso no es cálculo del motor.

    .venv/bin/python crates/sim-py/examples/p4.py [ticks por paso]

Cronometrar el mismo bucle en Rust y en Python no alcanza: la carga del equipo hace variar un
paso más que lo que se quiere medir. En cambio, acá se interceptan las dos funciones de MuJoCo
que hacen el trabajo, avanzar y leer. Lo que sobra del paso es lo que cuestan el puente y el
núcleo juntos, así que el resultado es un tope de lo que cuesta el puente. Necesita `cc`.
"""

import ctypes
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from time import perf_counter

import numpy as np
import sim_py

MUNDOS = 1024
PASOS = 400
TICKS = int(sys.argv[1]) if len(sys.argv) > 1 else 1
EXPERIMENTOS = ["06-humanoide", "05-cuadrupedo", "03-pendulo", "08-llevar"]

CRONOMETRO = r"""
#define _GNU_SOURCE
#include <dlfcn.h>
#include <mujoco/mjbatch.h>
#include <time.h>
double p4_avanzar, p4_leer;
static double now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec + t.tv_nsec * 1e-9;
}
// Python carga MuJoCo sin hacerlo visible para los demás: hay que pedirlo por su nombre.
static void* original(const char* name) {
  return dlsym(dlopen(BIBLIOTECA, RTLD_NOW | RTLD_NOLOAD), name);
}
int mjb_step(mjBatch* b, const int* ids, int nid, int nstep, int stage) {
  static __typeof__(mjb_step)* real;
  if (!real) real = (__typeof__(mjb_step)*)original("mjb_step");
  double start = now();
  int failed = real(b, ids, nid, nstep, stage);
  p4_avanzar += now() - start;
  return failed;
}
int mjb_apply(mjBatch* b, const int* ids, int nid, mjfBatchFunc func, void* arg, int save) {
  static __typeof__(mjb_apply)* real;
  if (!real) real = (__typeof__(mjb_apply)*)original("mjb_apply");
  double start = now();
  int failed = real(b, ids, nid, func, arg, save);
  p4_leer += now() - start;
  return failed;
}
"""


def con_cronometro():
    """Vuelve a ejecutar este archivo con las dos funciones interceptadas."""
    mujoco = Path(os.environ.get("MUJOCO_DIR", "vendor/mujoco")).resolve()
    with tempfile.TemporaryDirectory() as carpeta:
        fuente, biblioteca = Path(carpeta, "p4.c"), Path(carpeta, "p4.so")
        fuente.write_text(CRONOMETRO)
        real = (mujoco / "lib/libmujoco.so").resolve()
        orden = ["cc", "-O2", "-shared", "-fPIC", f"-I{mujoco}/include"]
        orden += [f'-DBIBLIOTECA="{real}"', "-o", biblioteca, fuente, "-ldl"]
        subprocess.run(orden, check=True)
        entorno = os.environ | {"LD_PRELOAD": str(biblioteca), "P4": "1"}
        return subprocess.run([sys.executable, *sys.argv], env=entorno).returncode


def medir(archivo, canales):
    cronometro = ctypes.CDLL(None)
    avanzar = ctypes.c_double.in_dll(cronometro, "p4_avanzar")
    leer = ctypes.c_double.in_dll(cronometro, "p4_leer")
    s = sim_py.Simulator(archivo, canales, worlds=MUNDOS, ticks=TICKS)
    ordenes = np.full((MUNDOS, len(s.motors)), 0.1, np.float32)
    tiempos = []
    for _ in range(PASOS):
        antes, inicio = (avanzar.value, leer.value), perf_counter()
        s.step(ordenes)
        total = perf_counter() - inicio
        fisica, lectura = avanzar.value - antes[0], leer.value - antes[1]
        tiempos.append((fisica, lectura, total - fisica - lectura))
    # Los primeros pasos incluyen el calentamiento.
    fisica, lectura, resto = np.median(np.array(tiempos[PASOS // 10 :]) * 1e3, axis=0)
    assert fisica > 0 and lectura > 0, "no se interceptó a MuJoCo"
    print(
        f"{Path(archivo).stem:<14} {s.observations.shape[1]:>8} {fisica:>8.3f} {lectura:>8.3f}"
        f" {resto:>8.3f} {100 * resto / (fisica + lectura + resto):>10.1f} %"
        f" {100 * resto / fisica:>13.1f} %",
        flush=True,
    )


def main():
    print(f"{MUNDOS} mundos, ticks por paso: {TICKS}, {os.cpu_count()} hilos. Medianas en ms por paso")
    print("experimento    sentidos   física   sentir    resto   del paso   de la física")
    for archivo in (f"experimentos/{nombre}.toml" for nombre in EXPERIMENTOS):
        todos = list(sim_py.Simulator(archivo, worlds=1).columns)
        medir(archivo, [canal for canal in todos if canal.startswith("articulacion/")])
        medir(archivo, todos)


if __name__ == "__main__":
    if "P4" in os.environ:
        main()
    else:
        sys.exit(con_cronometro())
