# CPU y GPU

**Pregunta:** ¿cómo se escribe el código de cada capa una sola vez y se ejecuta en CPU y en NVIDIA?

**Conclusión:** escribir los kernels en Rust con **CubeCL**, que genera CUDA, Vulkan y CPU desde la misma fuente. La [prueba P2](#resultado-de-la-prueba-p2) lo confirma. Es software en fase alfa, por lo que se aísla en `sim-compute`, con la versión fijada.

## Tres modos de uso

| Modo | Simulación | Aprendizaje | Cuándo conviene |
|---|---|---|---|
| **CPU** | CPU | CPU | Desarrollo, depuración, pocos mundos, cuerpos simples |
| **Mixto** | CPU | NVIDIA | Capa base y modelos reducidos, con cientos o miles de mundos |
| **GPU** | NVIDIA | NVIDIA | Miles de mundos, o capas con partículas y grillas densas |

El modo mixto suele pasarse por alto. [UniLab](https://arxiv.org/html/2605.30313v2) (mayo de 2026) simula en CPU y aprende en GPU en paralelo, e informa entrenamientos completos de 3 a 10 veces más rápidos en la misma máquina. La mejora viene de que simulador y aprendizaje dejan de turnarse la GPU. Con PPO, que obliga a esperar entre etapas, la diferencia casi desaparece (109 minutos contra 111 a 120).

Rendimiento en CPU que publica ese trabajo, en miles de pasos de entorno por segundo con MuJoCo:

| CPU | Cuadrúpedo Go2 | Humanoide G1 |
|---|---:|---:|
| i7-11800H (8 núcleos, portátil) | 82 | 35 |
| Ryzen 9 8945HX (portátil) | 246 | 155 |
| Threadripper 9980X | 916 | 518 |

El i7-11800H es lo más parecido a nuestro equipo. A 35 mil pasos por segundo, 100 millones de pasos de un humanoide llevan unos 48 minutos solo de simulación. El artículo no aclara si cuenta pasos de control o de física, así que hay que medirlo.

## Opciones para escribir kernels

| Opción | NVIDIA | CPU | GPU Intel de este equipo | Herramientas | Estado |
|---|---|---|---|---|---|
| [CubeCL](https://github.com/tracel-ai/cubecl) | CUDA | Sí, vía LLVM | Sí, Vulkan | Rust estable | Alfa. Estable 0.11.4 |
| [khal](https://github.com/dimforge/khal) + rust-gpu | CUDA | Sí, con rayon | Sí, WebGPU | Para CUDA: nightly fijado y CUDA Toolkit. Una de sus dos vías pide además LLVM 7 compilado a mano | Alfa, 22 commits |
| wgpu + WGSL | Solo vía Vulkan | No | Sí | Rust estable | Maduro |
| [NVIDIA Warp](https://github.com/NVIDIA/warp) | CUDA | Sí | No | Python | Maduro |
| CUDA C++ | CUDA | No | No | CUDA Toolkit | Maduro |

### Por qué CubeCL

- Única opción evaluada que cubre CUDA, CPU y la GPU de este equipo con Rust estable. Permite **desarrollar aquí sin NVIDIA** y ejecutar allá en CUDA.
- Licencia MIT / Apache-2.0 y versiones frecuentes. Es la base de Burn, así que tiene uso real.

### Qué falta comprobar

| Duda | Por qué importa | Respuesta |
|---|---|---|
| ¿Puede operar sobre memoria CUDA creada por otra librería? | Sin eso, cada paso copiaría datos entre el motor rígido y las capas. No se encontró documentación | Pendiente: prueba P3 |
| ¿Qué rendimiento da su backend de CPU? | Si es malo, hace falta una versión aparte con rayon | El de una versión escrita a mano, o más: [prueba P2](#resultado-de-la-prueba-p2) |
| ¿Soporta suma atómica f32? | La usa el reparto de partículas a grilla | Sí, en la CPU, en CUDA y en Vulkan si la GPU la tiene. Comprobado en una RTX 3060 |

Su README avisa que la API pública cambia entre versiones menores. Por eso ningún tipo de CubeCL debe aparecer en las interfaces entre módulos.

**Alternativa si falla:** kernels en Warp para NVIDIA y rayon para CPU. Se pierde la fuente única, pero ambas piezas son maduras.

### Resultado de la prueba P2

**Se cumple.** Los dos kernels se escribieron una sola vez y dan lo mismo en la CPU, en CUDA y en Vulkan. En la CPU rinden al menos lo que la misma cuenta escrita a mano. Se pedía la mitad.

Se mide con:

```bash
cargo run --release -p sim-compute --example p2_kernels -- 6
```

Hecha el 2026-12-23 en un Ryzen 5 5600G, de 6 núcleos y 12 hilos, con una RTX 3060. Son **millones de celdas o de partículas por segundo**, sumando todos los mundos. Cada valor es la mediana de cinco corridas.

- **Calor:** difusión en 3D. Cada celda mira a sus seis vecinas.
- **Reparto:** cada partícula suma su masa y su movimiento a los 27 nodos que la rodean, como en MLS-MPM. Hay 8 partículas por celda.
- **Veces** es la CPU con CubeCL frente a la versión a mano, las dos con 6 hilos.

Pidiendo muchas repeticiones de una vez:

| Cuenta | Grillas | A mano | CPU | Veces | CUDA | Vulkan |
|---|---:|---:|---:|---:|---:|---:|
| Calor | 1 × 32³ | 1365 | 3395 | **2,3** | 2288 | 4367 |
| Calor | 64 × 32³ | 2518 | 3508 | **1,3** | 31123 | 32477 |
| Calor | 1 × 64³ | 2179 | 5531 | **2,5** | 18220 | 33797 |
| Calor | 1 × 128³ | 2246 | 4945 | **2,1** | 32784 | 33879 |
| Calor | 1 × 256³ | 2214 | 2501 | **1,1** | 35224 | 34568 |
| Reparto | 1 × 32³ | 138 | 197 | **1,4** | 1656 | 1630 |
| Reparto | 16 × 32³ | 153 | 182 | **1,2** | 1954 | 1925 |
| Reparto | 1 × 64³ | 150 | 166 | **1,1** | 1836 | 1923 |
| Reparto | 1 × 96³ | 146 | 170 | **1,2** | 2003 | 1826 |

Esperando el resultado de cada una, como cuando otra parte del simulador lo necesita en el mismo tick:

| Cuenta | Grillas | A mano | CPU | Veces | CUDA | Vulkan |
|---|---:|---:|---:|---:|---:|---:|
| Calor | 1 × 32³ | 84 | 438 | **5,0** | 323 | 199 |
| Calor | 64 × 32³ | 1900 | 3296 | **1,6** | 13983 | 8758 |
| Calor | 1 × 64³ | 824 | 2382 | **2,9** | 2816 | 1758 |
| Calor | 1 × 128³ | 1850 | 3575 | **1,9** | 15808 | 8807 |
| Calor | 1 × 256³ | 2262 | 2428 | **1,1** | 30118 | 25659 |
| Reparto | 1 × 32³ | 123 | 187 | **1,5** | 1081 | 671 |
| Reparto | 16 × 32³ | 154 | 188 | **1,2** | 1885 | 1730 |
| Reparto | 1 × 64³ | 147 | 168 | **1,1** | 1821 | 1525 |
| Reparto | 1 × 96³ | 140 | 185 | **1,3** | 1966 | 1845 |

- **Coinciden.** La diferencia con la versión a mano no pasa de 1 en 100 mil en ningún destino. Es la tolerancia que exigen las pruebas.
- **Se repiten.** Dos corridas dan los mismos bits en cada destino. En la CPU, también con otra cantidad de hilos.
- **La GPU necesita trabajo.** Con muchas celdas o partículas rinde entre 7 y 14 veces más que la CPU. Con un solo mundo de 32³ y esperando cada paso, el calor va más lento en la GPU.
- **La comparación es justa.** La versión a mano compilada a medida de este procesador (`target-cpu=native`) no rinde más.

Lo que se aprendió para escribir los siguientes:

1. **La física se escribe una vez. El reparto del trabajo, una vez para la CPU y otra para la GPU.** La CPU quiere pocos lanzamientos y un trozo grande por hilo. La GPU, un hilo por celda. En el reparto, sumar primero en la memoria de cada grupo de hilos y después en la grilla rinde 13 veces más que sumar directamente en la grilla.
2. **Hay que dejar al menos dos hilos libres, y lo más estable es un hilo por núcleo.** CubeCL fija un trabajador en cada hilo del procesador, y el que lanza las cuentas compite con ellos. Con los 12, la CPU baja a entre 0,3 y 2,1 veces la versión a mano.
3. **En la GPU se suma en enteros de punto fijo.** Quien crea la cuenta declara lo máximo que cabe en un nodo, y si se supera, leer el resultado da un error.
4. **En Windows con las herramientas de MinGW (`x86_64-pc-windows-gnu`), solo funciona Vulkan.** Los modos de CPU y de CUDA necesitan un LLVM que CubeCL publica solo para las de Visual Studio. Queda la versión a mano. Además, cada ejecutable que use el módulo necesita la opción del enlazador que explica [`build.rs`](../../crates/sim-compute/build.rs).
5. **Pesa.** Un ejecutable con el módulo dentro ocupa 116 MB en Linux y 39 MB en Windows, sin datos de depuración. La primera compilación lleva unos 5 minutos. Por eso `cargo build` no lo incluye mientras ninguna capa lo use.

Límites de estos datos:

- La CPU y CUDA se midieron en Ubuntu dentro de Windows (WSL 2), y Vulkan en Windows. En WSL despertar a un hilo cuesta más, y eso perjudica sobre todo a la versión a mano con grillas pequeñas: de ahí las 5 veces.
- Sin WSL, en una máquina virtual con Linux y dos núcleos de un Xeon 6975P-C, la CPU da entre 1,0 y 2,3 veces la versión a mano.
- El equipo tenía otros programas abiertos. En la peor de las cinco corridas, la CPU dio 0,6 veces la versión a mano.
- **Sin probar:** la GPU Intel del equipo de desarrollo, que pedía el plan, y las herramientas de Visual Studio.
- **Ordenar las partículas queda fuera de la medida.** Hoy se hace una vez, en la CPU, al crear la cuenta. Un MPM completo tendrá que reordenarlas en la GPU cada pocos pasos.

## Lecciones para el diseño

1. **Lotes desde el inicio.** Los datos se guardan por campo y con todos los mundos contiguos (estructura de arreglos). Convertir después un motor de un solo mundo equivale a reescribirlo.
2. **Nada de copias CPU-GPU por paso.** En modo GPU todo vive en la GPU, incluidas observaciones y recompensas.
3. **Sin sumas atómicas en coma flotante.** No todas las GPU las tienen: a la Intel del equipo de desarrollo le faltan. Alternativas: enteros de punto fijo, u ordenar las partículas por celda. Ambas ayudan además a la reproducibilidad, porque la suma de enteros no depende del orden.
4. **f32 en GPU.** Obliga a trabajar con coordenadas locales a cada mundo y a cuidar las escalas, en especial con cuerpos milimétricos como las hormigas.
5. **La GPU no garantiza reproducibilidad.** [GPUSimBench](https://arxiv.org/html/2607.13059) encontró que MuJoCo Warp varía entre ejecuciones idénticas, mientras que MJX y Genesis no. Para depurar se usa el modo CPU.
6. **Kernels pocos y grandes.** Lanzar muchos kernels pequeños desperdicia la GPU. Conviene fusionar etapas, como hace la [literatura de MPM](https://doi.org/10.1145/3386569.3392442).

## Exportar sin Python

Warp 1.13 añadió, como experimental, [guardar un grafo de cálculo y ejecutarlo desde C++](https://github.com/NVIDIA/warp/releases/tag/v1.13.0) en CPU o GPU. En teoría permitiría lanzar MuJoCo Warp desde Rust sin Python. El formato cambia entre versiones, así que por ahora es una posibilidad y no una base.
