# Motores de cuerpos rígidos

**Pregunta:** ¿sobre qué se construye la capa base (gravedad, contactos, articulaciones)?

**Conclusión:** no escribir un solver propio. Usar **MuJoCo** en CPU, y decidir el backend NVIDIA entre **MuJoCo Warp** y **Nexus** con una prueba en hardware real.

## Panorama a diciembre de 2026

| Motor | Lenguaje | CPU | NVIDIA | Otras GPU | Licencia | Observaciones |
|---|---|---|---|---|---|---|
| [MuJoCo](https://github.com/google-deepmind/mujoco) | C | Sí | No | No | Apache-2.0 | Referencia en control y aprendizaje. Incluye músculos, tendones y un modelo de fluidos simplificado |
| [MuJoCo Warp](https://github.com/google-deepmind/mujoco_warp) | Python / Warp | Solo para depurar | Sí | AMD [publica una variante](https://rocm.docs.amd.com/projects/mujoco-warp/en/docs-26.10/what-is-mujoco-warp.html) | Apache-2.0 | Versión GPU de MuJoCo, con el mismo formato de modelos |
| [Newton](https://github.com/newton-physics/newton) | Python / Warp | Sí | Sí | No menciona | Apache-2.0 | Agrupa varios solvers: MuJoCo, Kamino, VBD, XPBD, MPM implícito y otros |
| [Rapier](https://github.com/dimforge/rapier) | Rust | Sí | No | No | Apache-2.0 | Maduro para juegos. Carga MJCF y URDF. Agrega y quita cuerpos en caliente |
| [Nexus](https://github.com/dimforge/nexus) | Rust | Para depurar | Sí | Sí, WebGPU | MIT / Apache-2.0 | Sucesor GPU de Rapier. Sus autores lo describen como temprano y experimental |
| Genesis | Python | Sí | Sí | Sin verificar | Sin verificar | El más rápido en la prueba de robots de PhysMark |
| [MotrixSim](https://github.com/Motphys/motrixsim-docs) | Núcleo en Rust | Sí | Sí | Sin verificar | **Núcleo cerrado** | Muy rápido en CPU, pero se distribuye como binario |

## Rendimiento medido

[PhysMark](https://physmark.dimforge.com/linux/robot/index.html) compara robots articulados en una RTX 5080 y 8 hilos de CPU. Lo publica Dimforge, autor de Rapier y Nexus, así que los resultados en los que MuJoCo le gana a Rapier van contra su propio interés.

Pasos de física por segundo, sumando todos los mundos. Calculado como `mundos / tiempo por paso`:

**Humanoide T1** (24 cuerpos, 23 actuadores)

| Mundos | Rapier CPU | MuJoCo CPU | Nexus CUDA | Genesis CUDA | Isaac CUDA | Newton CUDA |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 10 k | **27 k** | 1,7 k | 2,2 k | 0,5 k | 0,4 k |
| 64 | 76 k | **271 k** | 90 k | 119 k | 30 k | 27 k |
| 256 | 76 k | 274 k | 319 k | **417 k** | 118 k | 108 k |
| 1024 | 73 k | 274 k | 551 k | **1,22 M** | 442 k | 426 k |
| 4096 | 72 k | 276 k | 684 k | **1,62 M** | 877 k | sin resultado (timeout) |

**Cuadrúpedo Go1** (13 cuerpos, 12 actuadores)

| Mundos | Rapier CPU | MuJoCo CPU | Nexus CUDA | Genesis CUDA | Isaac CUDA | Newton CUDA |
|---:|---:|---:|---:|---:|---:|---:|
| 64 | 181 k | **334 k** | 153 k | 186 k | 44 k | 29 k |
| 256 | 177 k | 334 k | 521 k | **675 k** | 165 k | 115 k |
| 4096 | 150 k | 335 k | 1,72 M | **3,75 M** | 992 k | 1,23 M |

Tres lecturas:

1. **La CPU gana con pocos mundos.** El cruce está entre 64 y 256 mundos. Los modos CPU y GPU no compiten: cubren usos distintos.
2. **MuJoCo supera a Rapier en CPU** en todos los tamaños: unas 2 veces en el cuadrúpedo y casi 4 en el humanoide, con 4096 mundos.
3. **La ventaja de la GPU en robots es de 2 a 11 veces** con 4096 mundos, no de cientos.

Límites de estos datos: la página advierte que las pruebas fueron generadas con IA, no indica el modelo de CPU ni el paso de tiempo, y desactiva las autocolisiones. Sirven para ordenar opciones, no para predecir nuestro rendimiento.

## Por qué MuJoCo en CPU

- Es el más rápido de los medidos en CPU para cuerpos articulados.
- Desde la versión 3.17 (22 de octubre de 2026) trae una [API por lotes](https://mujoco.readthedocs.io/en/latest/changelog.html) que simula muchas copias de un modelo en su propio grupo de hilos, con resultado **idéntico bit a bit para cualquier cantidad de hilos**. Es justo lo que pide el requisito C2.
- Se usa desde Rust con un puente propio sobre la librería oficial 4.2.0. Se descartó [mujoco-rs](https://docs.rs/crate/mujoco-rs/7.2.1) por su licencia: ver [D3](../decisiones.md#d3-mujoco-para-la-capa-base-en-cpu).
- Trae de fábrica [fuerzas de fluido](https://mujoco.readthedocs.io/en/3.6.0/computation/fluid.html) con masa añadida, arrastre y sustentación, y un vector de viento. Son los niveles más baratos de agua y atmósfera.
- MuJoCo Warp lee los mismos modelos, lo que facilita la equivalencia entre CPU y GPU.

### Limitaciones que condicionan el diseño

- El modelo se compila antes de simular. Agregar cuerpos durante la ejecución es caro, y eso afecta a los granos de tierra sueltos o a una colonia que crece. Se resuelve con reservas de cuerpos o con las capas propias, que no dependen de MuJoCo.
- Según [Dimforge](https://dimforge.com/blog/2026/10/25/dimforge-Q3-technical-report), MuJoCo y sus variantes escalan mal más allá de unos cientos de cuerpos en una misma escena. Es una afirmación de un competidor, pero coincide con el uso para el que fue diseñado.

### Resultado de la prueba P1

Hecha el 2026-12-23 en el equipo de desarrollo, limitada a 8 de sus 16 hilos. Pasos de física por segundo, sumando todos los mundos:

| Mundos | Hilos | Humanoide | Humanoide, con fuerzas por mundo | Cuadrúpedo | Cuadrúpedo, con fuerzas por mundo |
|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 63 k | 37 k | 124 k | 96 k |
| 64 | 8 | 183 k | 85 k | 637 k | 275 k |
| 1024 | 1 | 38 k | 20 k | 144 k | 95 k |
| 1024 | 8 | 98 k | 105 k | 747 k | 435 k |
| 4096 | 8 | 186 k | 95 k | 631 k | 370 k |

- **Fuerzas distintas en cada mundo:** funcionan. Una prueba automática comprueba que cada mundo se mueve según la suya.
- **Reproducible:** idéntico bit a bit con 1, 2, 5 y 8 hilos, y avanzando de a 1, 50 o 1000 pasos. En una corrida anterior, también con 16.
- **Rendimiento:** el humanoide supera los 50 mil pasos por segundo exigidos.

Límites de estos datos: el equipo tenía otra carga, y entre corridas los valores del humanoide variaron más del doble. Sirven para confirmar el orden de magnitud, no para comparar configuraciones entre sí. **La comparación con Rapier no se hizo.**

Aplicar fuerzas obliga a leer y escribir los datos de cada cuerpo en cada paso, y hoy eso se hace en un solo hilo. Es la primera optimización a probar cuando el rendimiento importe.

Se repite con `cargo run --release -p sim-rigid --example p1_lotes modelos/humanoide.xml`.

## El backend NVIDIA

| | MuJoCo Warp | Nexus |
|---|---|---|
| Física igual a la de CPU | Mismo modelo y formulación, con [algunas funciones sin soportar](https://github.com/google-deepmind/mujoco_warp) | No: usa el solver Soft-TGS, distinto al de MuJoCo |
| Integración con Rust | Necesita Python, o exportar el grafo de cálculo a C++ (experimental) | Directa |
| Madurez en robots | Base de mjlab y de Newton | Articulaciones y MJCF [experimentales](https://dimforge.com/blog/2026/07/01/dimforge-Q2-technical-report) |
| Agregar cuerpos en caliente | Sin verificar | Sí |
| Reproducibilidad | [Varía entre ejecuciones](https://arxiv.org/html/2607.13059) | En la misma máquina, con cerca de 10 % de costo |

**Favorito inicial: MuJoCo Warp**, porque una política entrenada en NVIDIA se puede verificar en CPU con la misma formulación física. La necesidad de Python molesta poco, porque el entrenamiento ya corre en Python. La decisión final requiere la prueba P3 del [plan](../plan.md#fase-0-pruebas-de-viabilidad).

## Alternativas descartadas

- **Solver propio.** Es el componente más difícil de hacer bien y el que menos diferencia a este proyecto. El valor propio está en las capas.
- **Extender Newton y prescindir de Rust.** Es la alternativa más seria, porque ya integra MuJoCo, MPM y acoplamiento entre solvers en NVIDIA. Se descarta como base por lo que se explica en [D1](../decisiones.md#d1-rust-como-lenguaje-del-motor), pero se usa como referencia para validar.
- **MotrixSim.** El núcleo no es de código abierto, así que no se podría acoplar con capas propias a bajo nivel.
