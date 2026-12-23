# CPU y GPU

**Pregunta:** ¿cómo se escribe el código de cada capa una sola vez y se ejecuta en CPU y en NVIDIA?

**Conclusión:** escribir los kernels en Rust con **CubeCL**, que genera CUDA, Vulkan y CPU desde la misma fuente. Es software en fase alfa, por lo que se aísla detrás de una interfaz propia y se valida antes de adoptarlo.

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

| Duda | Por qué importa | Se resuelve en |
|---|---|---|
| ¿Puede operar sobre memoria CUDA creada por otra librería? | Sin eso, cada paso copiaría datos entre el motor rígido y las capas. No se encontró documentación | Prueba P3 |
| ¿Qué rendimiento da su backend de CPU? | Si es malo, hace falta una versión aparte con rayon | Prueba P2 |
| ¿Soporta suma atómica f32? | La usa el reparto de partículas a grilla | Prueba P2 |

Su README avisa que la API pública cambia entre versiones menores. Por eso ningún tipo de CubeCL debe aparecer en las interfaces entre módulos.

**Alternativa si falla:** kernels en Warp para NVIDIA y rayon para CPU. Se pierde la fuente única, pero ambas piezas son maduras.

## Lecciones para el diseño

1. **Lotes desde el inicio.** Los datos se guardan por campo y con todos los mundos contiguos (estructura de arreglos). Convertir después un motor de un solo mundo equivale a reescribirlo.
2. **Nada de copias CPU-GPU por paso.** En modo GPU todo vive en la GPU, incluidas observaciones y recompensas.
3. **Sin sumas atómicas en coma flotante.** La GPU de este equipo no las tiene. Alternativas: enteros de punto fijo, u ordenar las partículas por celda. Ambas ayudan además a la reproducibilidad, porque la suma de enteros no depende del orden.
4. **f32 en GPU.** Obliga a trabajar con coordenadas locales a cada mundo y a cuidar las escalas, en especial con cuerpos milimétricos como las hormigas.
5. **La GPU no garantiza reproducibilidad.** [GPUSimBench](https://arxiv.org/html/2607.13059) encontró que MuJoCo Warp varía entre ejecuciones idénticas, mientras que MJX y Genesis no. Para depurar se usa el modo CPU.
6. **Kernels pocos y grandes.** Lanzar muchos kernels pequeños desperdicia la GPU. Conviene fusionar etapas, como hace la [literatura de MPM](https://doi.org/10.1145/3386569.3392442).

## Exportar sin Python

Warp 1.13 añadió, como experimental, [guardar un grafo de cálculo y ejecutarlo desde C++](https://github.com/NVIDIA/warp/releases/tag/v1.13.0) en CPU o GPU. En teoría permitiría lanzar MuJoCo Warp desde Rust sin Python. El formato cambia entre versiones, así que por ahora es una posibilidad y no una base.
