# Aprendizaje

**Pregunta:** ¿cómo se conecta el motor con el entrenamiento de las redes?

**Conclusión:** motor en Rust, entrenamiento en **Python con PyTorch**, y memoria compartida entre ambos. Empezar con **PPO** y pasar a un algoritmo off-policy cuando haya una NVIDIA disponible.

## Algoritmos

| Algoritmo | Tipo | Cuándo usarlo |
|---|---|---|
| **PPO** | On-policy | Punto de partida: robusto, muy documentado, fácil de depurar |
| **FastSAC / FastTD3** | Off-policy | Con NVIDIA. Un trabajo informa [caminata humanoide en 15 minutos](https://arxiv.org/abs/2512.01996v1) con una RTX 4090 y miles de mundos |
| **FlashSAC** | Off-policy | Similar. Hace [menos actualizaciones con redes mayores](https://arxiv.org/abs/2604.04539) |

Los algoritmos off-policy reutilizan datos pasados y toleran que simulación y aprendizaje avancen a distinto ritmo. Eso los hace encajar con el modo mixto de [CPU y GPU](02-cpu-gpu.md#tres-modos-de-uso).

Esos tiempos dependen de miles de mundos en paralelo sobre una GPU potente. No se encontraron resultados comparables con pocos mundos.

## En qué se puede entrenar

| Hardware | Situación |
|---|---|
| NVIDIA | Soporte completo |
| CPU | Funciona con PyTorch y redes pequeñas. Suficiente para péndulo, saltador y quizás cuadrúpedo |
| GPU Intel de este equipo | [No figura](https://docs.pytorch.org/docs/2.15/notes/get_start_xpu.html) entre las validadas por PyTorch, que apunta a Core Ultra y Arc. No contar con ella |

[PufferLib](https://puffer.ai/docs.html) 5.0 no ofrece entrenamiento en CPU, así que no sirve para desarrollar aquí. Su contrato de datos sí es un buen modelo: cada observación, acción, recompensa y fin de episodio vive en un único bloque contiguo para todos los mundos.

## Por qué no entrenar en Rust

[Burn](https://github.com/tracel-ai/burn) es la opción natural y avanza rápido, pero su soporte de aprendizaje por refuerzo es [reciente](https://burn.dev/blog) (añadido en la 0.21, de mayo de 2026) y no se encontró confirmación de que incluya PPO. Entrenar ahí significaría depurar a la vez el simulador, el algoritmo y la librería.

Usar en Rust una política **ya entrenada** es otra cosa: se exporta a ONNX y se ejecuta en el visor sin Python.

## Interfaz

- **PyO3** para exponer el motor como módulo de Python, liberando el GIL durante cada paso.
- **NumPy sin copia** en CPU y **DLPack** en GPU, para que PyTorch lea directamente la memoria del simulador.
- Un paso de la interfaz avanza **todos** los mundos. Nunca se cruza la frontera Python-Rust mundo por mundo.
- Reinicio automático por mundo cuando termina su episodio, distinguiendo **fin por fracaso** de **corte por tiempo**. Confundirlos sesga el aprendizaje.

En CPU se usan `sim-py` y [`sim-env`](../../crates/sim-env) para los episodios de entrenamiento.

### Usar el módulo

Hace falta **Python 3.12 o posterior** y, por ahora, **Linux**: en Windows el módulo no se compila, porque nadie lo probó. Desde la carpeta del proyecto, con [MuJoCo instalado](../uso.md#instalación):

```bash
python3 -m venv .venv && .venv/bin/pip install maturin numpy
```

```bash
. .venv/bin/activate && maturin develop --release -m crates/sim-py/Cargo.toml
```

El segundo se repite cuando cambia el código en Rust. Puede avisar que falta `patchelf`: no importa. El módulo recuerda dónde está `vendor/`, así que si se mueve el proyecto hay que volver a instalarlo.

```python
import numpy as np
import sim_py

canales = ["cuerpo/tronco/posicion", "articulacion/cadera_di/angulo"]
s = sim_py.Simulator("experimentos/05-cuadrupedo.toml", canales, worlds=1024, ticks=5)
altura = s.columns["cuerpo/tronco/posicion"].start + 2
ordenes = np.zeros((s.worlds, len(s.motors)), np.float32)

for _ in range(200):
    sentidos = s.step(ordenes)  # una fila por mundo
print(sentidos[:, altura].mean(), s.unstable_worlds)
s.save("desde Python")  # se abre con el panel o la consola
```

- **Los canales** son los que muestra `simulador-cli <experimento> --canales`, también las medidas. Sin indicarlos se leen todos, que cuesta más.
- **El control del experimento no se usa,** ni siquiera si es un cerebro. Hasta la primera orden, los motores quedan como los deja el modelo.
- **Tampoco se usan sus [intentos](../experimentos.md#intentos):** ningún mundo vuelve a empezar solo. Hacerlo sin avisar mezclaría dos intentos en el aprendizaje, y avisar es parte de `entornos`.
- **Los experimentos de [módulos](../modulos.md)** se abren con su nombre, como `"ejemplo/tentetieso:enderezarse"`.
- **Cada paso devuelve un arreglo nuevo,** y los anteriores no cambian. `torch.from_numpy(sentidos)` tampoco copia.
- **Las órdenes** se copian al recibirlas. Lo más rápido es pasarlas en `float32`; un valor que no sea finito es un error, y no avanza nada.
- **`simulador.local.toml`** se respeta si está en la carpeta desde la que se ejecuta. Conviene crear el simulador antes de usar PyTorch, para que el límite también valga para sus hilos.

Las pruebas del módulo se saltan, con un aviso, si el `python3` del sistema no tiene NumPy. Para usar el del entorno:

```bash
PYTHON=$PWD/.venv/bin/python cargo test --release -p sim-py
```

### Versión de Python

**De 3.12 a 3.15**, según lo publicado en PyPI el 2026-12-23: PyTorch 2.16 ofrece paquetes para 3.11 a 3.15, y NumPy 2.5 exige 3.12. El módulo usa la interfaz estable de Python (abi3), así que uno solo sirve para todas esas versiones.

Las pruebas del módulo pasan con Python 3.12, 3.13, 3.14 y 3.15. Con Python 3.14, una red de PyTorch 2.15 movió 64 humanoides leyendo la memoria del simulador, sin copia. Con 3.15 y PyTorch 2.16 se entrenó el [péndulo](#entrenar-una-red). No se probó con GPU.

### Resultado de la prueba P4

**Se cumple leyendo lo que usa una política, y no se cumple en un caso extremo:** leer la escena entera en cada tick. Se mide con:

```bash
.venv/bin/python crates/sim-py/examples/p4.py
```

1024 mundos en una máquina virtual con 4 hilos de un Xeon a 2,3 GHz. Medianas en milisegundos por paso, con **un tick por paso**, que es el caso más exigente. «Resto» es todo lo que no es MuJoCo, o sea el puente y también el núcleo: es un tope de lo que cuesta el puente.

| Experimento | Valores por mundo | Física | Sentir | Resto | Del paso | De la física sola |
|---|---:|---:|---:|---:|---:|---:|
| Humanoide | 55 | 4,07 | 3,85 | 0,12 | **1,5 %** | 3,0 % |
| Cuadrúpedo | 37 | 1,77 | 1,54 | 0,06 | **1,7 %** | 3,2 % |
| Péndulo doble | 4 | 0,54 | 0,15 | 0,02 | **2,7 %** | 3,6 % |
| Llevar un cubo | 35 | 2,17 | 1,99 | 0,07 | **1,7 %** | 3,3 % |
| Humanoide, todo | 438 | 4,28 | 4,57 | 0,62 | 6,6 % | 14,6 % |
| Cuadrúpedo, todo | 253 | 1,81 | 1,85 | 0,26 | 6,7 % | 14,4 % |
| Péndulo doble, todo | 44 | 0,55 | 0,19 | 0,03 | 3,8 % | 5,4 % |
| Llevar un cubo, todo | 432 | 2,19 | 2,44 | 0,58 | 11,1 % | 26,4 % |

Las primeras cuatro filas leen el ángulo y la velocidad de cada articulación. Repetido con la máquina virtual un 50 % más lenta, dieron entre 2,2 y 2,5 % del paso, y como mucho 4,8 % de la física sola. Con 5 ticks por orden, lo habitual al entrenar, el resto baja a entre 0,6 y 1,2 % del paso en esos casos, y a 4,4 % como máximo leyéndolo todo.

**El resultado es idéntico al de ejecutar sin Python.** Las pruebas mueven todos los experimentos con órdenes distintas en cada mundo, y comparan bit a bit el estado final y cada valor sentido con los del mismo experimento armado como lo hace la consola.

**Lo que más pesa no es el puente, sino sentir.** Leer, aunque sea poco, cuesta casi tanto como un tick de física en cuerpos con contactos, porque MuJoCo recalcula las fuerzas sobre una copia para no alterar la simulación. Conviene decidir cada varios ticks.

### Entrenar por lotes

`sim_py.Environment` recibe un experimento, una lista de canales físicos en el orden de las columnas y un límite de pasos por episodio. Un paso aplica la misma orden durante `ticks` pasos de física. El entrenador sustituye el control y los intentos del archivo. Cada fila de órdenes sigue el orden de `env.motors`, que indica también los límites de cada motor.

```python
import numpy as np
from sim_py import Environment

env = Environment("experimentos/05-cuadrupedo.toml", ["cuerpo/tronco/posicion/z"],
                  worlds=64, seed=7, ticks=5, limit=500,
                  mass=np.linspace(0.9, 1.1, 64), friction=np.linspace(1.2, 0.8, 64))

def evaluar(final):
    altura = final[:, 0]
    return altura - 0.3, altura < 0.15

obs = env.reset()
ordenes = np.tile([0., 0.8, -1.45] * 4, (env.worlds, 1))
obs, recompensa, fracaso, corte, final = env.step(ordenes, evaluar)
```

El simulador llama a `evaluar` una vez por lote, antes de reiniciar. Debe devolver dos vectores de longitud `env.worlds`, uno de recompensas finitas y otro de booleanos. Si falla el evaluador hay que llamar a `reset()` para volver a la semilla inicial.

- `fracaso` indica el fin que decide la tarea. Si coincide con el límite, prevalece el fracaso.
- `corte` indica que se agotó el tiempo. Para estimar el valor restante se usa `final`, que contiene la última observación de cada transición.
- `obs` ya tiene la nueva pose en las filas de `fracaso | corte`. Los demás mundos continúan. Trata las observaciones como datos de lectura, pues cuando nadie termina ambas matrices comparten memoria.

Los factores positivos `mass` y `friction` se fijan al crear el lote y se conservan entre episodios. Multiplican respectivamente masas e inercias y los tres coeficientes de fricción del modelo. MuJoCo recalcula sus constantes, y cada mundo se mueve bit a bit como un modelo con esos valores.

- **Las capas también usan la masa variada.** El viento, el agua y la arena mueven a cada mundo [igual que a un modelo con esa masa](../../crates/sim-env/tests/masas.rs), aun con la trigésima parte.
- **Se leen los canales del motor, no las medidas.** Lo que haga falta de ellas se calcula en `evaluar`. Para leerlas está `Simulator`.
- **Un mundo con valores inválidos detiene a todos:** `step` da un error, y hay que llamar a `reset()`.
- **Sirven los experimentos de los módulos instalados** y las escenas que unen varios modelos.

La [prueba de episodios](../../crates/sim-py/tests/puente.py) intercala fracasos y cortes en 2048 mundos durante doce pasos. También compara las velocidades con uno y tres hilos al cambiar la masa y la fricción. [Otra prueba](../../crates/sim-env/tests/igual.rs) comprueba que todos los experimentos se mueven igual que con el simulador, también al volver a empezar. Con 1024 humanoides y 4 ticks por paso, cada llamada tardó 27,6 ms, frente a 25,0 con `Simulator`.

### Entrenar una red

En [`entrenamiento/`](../../entrenamiento) hay un entrenador con PPO y una tarea resuelta: sostener el péndulo del [carro](../../experimentos/13-carro.toml) hacia arriba durante 10 segundos, empujando solo el carro. Con el [módulo instalado](#usar-el-módulo) falta PyTorch. Esta es su versión para CPU, y todo el entorno ocupa 1,1 GB:

```bash
.venv/bin/pip install torch --index-url https://download.pytorch.org/whl/cpu
```

```bash
.venv/bin/python entrenamiento/entrenar.py pendulo --semilla 1
```

La red y su curva quedan en `runs/pendulo/semilla-1/`. PyTorch hace falta solo para entrenar: usar una red ya entrenada pide apenas NumPy.

#### Ver lo que aprendió

El proyecto incluye la red de la semilla 1. Se pone en marcha en una terminal:

```bash
.venv/bin/python entrenamiento/mostrar.py
```

Después se inicia **Péndulo en equilibrio** en el panel, a cualquier velocidad o tick a tick. La red se conecta como un [cerebro externo](../cerebros.md), así que la sesión se puede guardar y repetir sin ella. Para ver otra, se agrega su archivo al comando.

#### Resultado

![Cinco curvas: todas las semillas llegan a sostener el péndulo los 10 segundos](../imagenes/pendulo-curvas.svg)

Cada curva es lo que dura, en promedio, un intento nuevo y sin explorar, en 256 mundos. **Resuelto** quiere decir que desde ahí todas las pruebas llegaron al final en al menos el 99 % de los intentos.

| Semilla | Decisiones hasta resolverlo | Tiempo entrenando | Al terminar |
|---|---:|---:|---:|
| 1 | 147 mil | 5,0 s | 100 % |
| 2 | 295 mil | 6,3 s | 100 % |
| 3 | 295 mil | 5,2 s | 100 % |
| 4 | 279 mil | 4,2 s | 100 % |
| 5 | 164 mil | 4,2 s | 100 % |

Se midió con 256 mundos y 8 hilos de un Core de 10 núcleos, sin tarjeta gráfica. El tiempo no incluye las pruebas intermedias, que tardan más que aprender: con ellas, cada semilla lleva cerca de un minuto. Sin red, el péndulo cae en poco más de un segundo.

- **Aguanta más de lo que practicó.** Las cinco redes lo sostienen también durante un minuto, seis veces lo que duraba cada intento, y con un cuerpo de entre un cuarto y cuatro veces su masa.
- **Da siempre lo mismo.** Con la misma semilla sale la misma red, bit a bit, con 2 o con 8 núcleos. Vale para un hilo de PyTorch, que es lo normal: con redes pequeñas, repartir el trabajo entre cuatro tarda igual y gasta casi el triple de CPU.
- **Los cortes por tiempo aquí casi no importan.** Con tres semillas se probó a tomarlos por fracasos, que es el error clásico. Tardó lo mismo en resolverse, pero la red pasó a esperar menos de lo que de verdad gana: entre 0,75 y 0,94 sobre 1, cuando bien hecho da entre 0,99 y 1. En una tarea más difícil ese error puede pesar.
- **Es una tarea fácil.** Un regulador clásico de cuatro números también la resuelve. Lo que demuestra es que el circuito completo funciona, no que el entrenador sirva para una criatura con muchas articulaciones. Eso está por verse.

Para repetir la gráfica, después de entrenar las semillas que se quieran:

```bash
.venv/bin/python entrenamiento/curvas.py pendulo curvas.svg
```

#### Enseñar otra cosa

Se agrega una `Tarea` en [`tareas.py`](../../entrenamiento/tareas.py): el experimento, los canales que siente, cuánto dura un intento, y una función que da el premio y dice si fracasó. El entrenador, [`ppo.py`](../../entrenamiento/ppo.py), no sabe nada de ninguna tarea.

- **El premio conviene entre 0 y 1** por decisión. Así lo que la red espera ganar también queda en ese rango.
- **Si el cuerpo pesa distinto en cada mundo,** lo que aprende tolera mejor las diferencias. El péndulo se entrenó con entre 0,8 y 1,2 veces su masa.
- **La orden llega un turno tarde en el panel,** 20 ms en el péndulo, porque un cerebro externo responde mientras el cuerpo sigue. Al entrenar no hay demora. El péndulo lo tolera, y otro cuerpo podría no hacerlo.

### Qué le falta al núcleo

`Simulation` no permite leer canales sueltos: solo se los entrega a un control, antes de decidir, o a un medidor. El puente agrega un medidor que se queda con los valores, y eso trae dos problemas:

- **Una copia y un arreglo temporal de más por paso.** Es lo que hace que leerlo todo pase del 5 %.
- **Depende de que `Simulation::measure` recorra los mundos en orden.** Las pruebas lo vigilan, pero no es parte del contrato.

**Propuesta para quien coordina:** agregar `Simulation::read(&mut self, channels, out)`, que solo llame al `read` que ya tiene el motor. En una copia de prueba, leer todo bajó de 6,6 a 4,1 % en el humanoide y de 6,7 a 3,4 % en el cuadrúpedo, y el medidor deja de hacer falta. No se probó con medidas, que habría que seguir agregando aparte.

## Prácticas que el motor debe facilitar

| Práctica | Qué exige del motor |
|---|---|
| Variar la física entre mundos (masa, fricción, densidad) | Parámetros por mundo. La API por lotes de MuJoCo [lo permite](https://mujoco.readthedocs.io/en/latest/changelog.html) |
| Dificultad progresiva | Cambiar la tarea y el terreno al reiniciar un episodio |
| Imitar movimientos de referencia | Cargar trayectorias y arrancar episodios desde cualquier punto |
| Retomar o ramificar una simulación | Guardar y restaurar el estado completo |
| Frecuencia de control distinta a la de física | Varios pasos de física por cada decisión. Valores habituales: control a 50 Hz y física a 200 Hz |

## Músculos

MuJoCo permite actuar con músculos y tendones además de motores. Hay antecedentes con animales, como [OstrichRL](https://arxiv.org/pdf/2112.06061), un avestruz musculoesquelético. Producen movimiento más natural a cambio de un control bastante más difícil. Quedan como extensión: primero motores.
