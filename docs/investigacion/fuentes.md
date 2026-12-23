# Fuentes

Consultadas el 2026-12-23.

**Grado de verificación**

- **Leída:** se consultó la página o el artículo, completo o en parte.
- **Resumen:** solo se vio el extracto de un buscador. Sirve para orientar. Antes de apoyar una decisión en ella hay que leer el original.

## Motores y rendimiento

| Fuente | Usada para | Grado |
|---|---|---|
| [PhysMark, robots en Linux](https://physmark.dimforge.com/linux/robot/index.html) | Comparación de motores en CPU y GPU | Leída |
| [UniLab, arXiv 2605.30313](https://arxiv.org/html/2605.30313v2) | Simulación en CPU con aprendizaje en GPU | Leída en parte, sin la sección de limitaciones |
| [GPUSimBench, arXiv 2607.13059](https://arxiv.org/html/2607.13059) | Reproducibilidad de simuladores en GPU | Leída en parte |
| [mjlab, arXiv 2601.22074](https://arxiv.org/html/2601.22074v1) | Uso de MuJoCo Warp para entrenar | Leída |
| [MuJoCo, registro de cambios](https://mujoco.readthedocs.io/en/latest/changelog.html) | API por lotes, versiones | Leída en parte: 3.17.0 y 4.2.0 sí, 4.0 y 4.1 no |
| [MuJoCo, simulación](https://mujoco.readthedocs.io/en/latest/programming/simulation.html) | Hilos y lotes | Leída en parte |
| [MuJoCo, fluidos](https://mujoco.readthedocs.io/en/3.6.0/computation/fluid.html) | Modelo de elipsoide y viento | Resumen |
| [MuJoCo Warp](https://github.com/google-deepmind/mujoco_warp) | Requisitos y funciones faltantes | Leída |
| [MuJoCo Warp en AMD](https://rocm.docs.amd.com/projects/mujoco-warp/en/docs-26.10/what-is-mujoco-warp.html) | Existencia de una variante para AMD | Resumen |
| [mujoco-rs 7.2.1](https://docs.rs/crate/mujoco-rs/7.2.1) | Acceso desde Rust. Descartado: su licencia tiene una reserva sobre entrenar modelos de aprendizaje automático | Leída, licencia incluida |
| MuJoCo 4.2.0, `mjbatch.h` y pruebas propias | La API por lotes acepta fuerzas externas distintas por mundo | Comprobado con código |
| [Newton](https://github.com/newton-physics/newton) y [versiones](https://github.com/newton-physics/newton/releases) | Solvers disponibles, MPM, acoplamiento | Leída |
| [Rapier, registro de cambios](https://github.com/dimforge/rapier/blob/master/CHANGELOG.md) | Estado del motor | Leída |
| [Nexus](https://github.com/dimforge/nexus) | Estado del motor | Leída |
| Dimforge: [objetivos 2026](https://dimforge.com/blog/2026/01/09/the-year-2025-in-dimforge), [T2](https://dimforge.com/blog/2026/07/01/dimforge-Q2-technical-report), [T3](https://dimforge.com/blog/2026/10/25/dimforge-Q3-technical-report) | Hoja de ruta, MPM, CUDA | Leídas |
| [MotrixSim](https://github.com/Motphys/motrixsim-docs) | Licencia y arquitectura | Leída |

## Cómputo

| Fuente | Usada para | Grado |
|---|---|---|
| [CubeCL](https://github.com/tracel-ai/cubecl) | Backends, estado, licencia | Leída |
| [khal](https://github.com/dimforge/khal) | Backends y herramientas necesarias | Leída |
| [NVIDIA Warp 1.13](https://github.com/NVIDIA/warp/releases/tag/v1.13.0) | Ejecución sin Python | Leída |
| [MPM en varias GPU (2020)](https://doi.org/10.1145/3386569.3392442) | Fusión de kernels | Resumen |
| [crates.io](https://crates.io) | Versiones de dependencias | Consultada directamente |

## Aprendizaje

| Fuente | Usada para | Grado |
|---|---|---|
| [Caminata humanoide en 15 minutos, arXiv 2512.01996](https://arxiv.org/abs/2512.01996v1) | FastSAC y FastTD3 | Resumen |
| [FlashSAC, arXiv 2604.04539](https://arxiv.org/abs/2604.04539) | Algoritmo off-policy | Resumen |
| [PufferLib](https://puffer.ai/docs.html) | Contrato de datos, falta de entrenamiento en CPU | Leída |
| [PyTorch XPU](https://docs.pytorch.org/docs/2.15/notes/get_start_xpu.html) | Soporte de GPU Intel | Resumen |
| [Burn](https://github.com/tracel-ai/burn) y [su blog](https://burn.dev/blog) | Aprendizaje por refuerzo en Rust | Resumen |
| [OstrichRL, arXiv 2112.06061](https://arxiv.org/pdf/2112.06061) | Músculos en animales | Resumen |

## Suelo

| Fuente | Usada para | Grado |
|---|---|---|
| [3D-RFT, arXiv 2205.14920](https://arxiv.org/abs/2205.14920) | Ley de la fuerza resistiva, sus coeficientes, las curvas de las pruebas y límites | Leída, con su información suplementaria |
| [GM-Loco, arXiv 2609.10286](https://arxiv.org/html/2609.10286) | 3D-RFT en entrenamiento paralelo | Leída |
| [Cuadrúpedo lunar, arXiv 2606.10273](https://arxiv.org/html/2606.10273) | Costo e inestabilidades del suelo blando | Leída |
| [Servin y otros, arXiv 2011.00459](https://arxiv.org/abs/2011.00459) | Enfoque híbrido para excavación | Solo el resumen del artículo |
| [Hormigas excavando, PNAS 2021](https://authors.library.caltech.edu/records/nm7th-hgm94) | Arcos de descarga en túneles | Resumen |
| [Excavación en animales blandos, 2023](https://www.frontiersin.org/journals/robotics-and-ai/articles/10.3389/frobt.2023.1057876/full) | Mecanismo de anclaje | Resumen |
| [Tesis sobre robot lombriz, Auburn](https://etd.auburn.edu/handle/10415/10361) | Suelo como masas y resortes | Resumen |
| [OpenSimRoot](https://pmc.ncbi.nlm.nih.gov/articles/PMC5575537) | Crecimiento de raíces | Resumen |

## Agua

| Fuente | Usada para | Grado |
|---|---|---|
| [Simple Models, Real Swimming, arXiv 2602.23283](https://arxiv.org/html/2602.23283) | Precisión del modelo de fuerzas | Leída |
| [FishGym, arXiv 2206.01683](https://ar5iv.labs.arxiv.org/html/2206.01683) | Costo del fluido completo | Leída |
| [MarineGym, arXiv 2503.09203](https://arxiv.org/pdf/2503.09203) | Escala con hidrodinámica simplificada | Resumen |
| [Fluidos en WebGPU, Codrops](https://tympanus.net/codrops/2025/02/26/webgpu-fluid-simulations-high-performance-real-time-rendering/) | MLS-MPM contra SPH en GPU integrada | Leída |

## Atmósfera y química

| Fuente | Usada para | Grado |
|---|---|---|
| [Cuadricóptero con viento, arXiv 2607.01528](https://arxiv.org/abs/2607.01528) | Viento medio más turbulencia | Resumen |
| [Viento para simulación de drones, arXiv 1905.09954](https://ar5iv.labs.arxiv.org/html/1905.09954) | Límite de Dryden sin velocidad | Resumen |
| [Explosión de metales alcalinos, Nature Chemistry 2015](https://www.nature.com/articles/nchem.2161.pdf) | Mecanismo de la reacción | Resumen |
| [NIST-JANAF](https://janaf.nist.gov/) | Entalpías de formación | Resumen |
| [FlameForge, arXiv 2412.16735](https://arxiv.org/pdf/2412.16735) | Simplificación de la combustión | Resumen |
| [Arena que cae en 3D](https://cis.temple.edu/tagit/publications/TAGIT-TR-18.pdf) | Autómata celular paralelo | Resumen |

## Módulos y conexiones

| Fuente | Usada para | Grado |
|---|---|---|
| [Wasmtime, ejecución determinista](https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html) | Qué desactivar para obtener resultados repetibles | Leída |
| [Wasmtime, versiones](https://docs.wasmtime.dev/stability-release.html) | Soporte largo cada 12 versiones, durante 24 meses | Leída |
| [Wasmtime en crates.io](https://crates.io/crates/wasmtime) | Versión 48.0.12, Rust mínimo y licencia | Leída |
| [WebAssembly, modelo de componentes](https://github.com/WebAssembly/component-model) | Alternativa al contrato propio | Resumen |
| Zed: [extensiones](https://zed.dev/blog/zed-decoded-extensions) y [por qué WebAssembly](https://zed.dev/blog/language-extensions-part-1) | Uso de WebAssembly para código de terceros | Leída en parte |
| [MuJoCo, extensiones](https://mujoco.readthedocs.io/en/stable/programming/extension.html) | Capacidades, atributos y estado de sus plugins | Leída en parte |
| [Gazebo, plugins](https://gazebosim.org/api/sim/9/createsystemplugins.html) | Momentos de llamada | Resumen |
| [FMI 3.0](https://fmi-standard.org/docs/3.0) | Descripción de variables y unidades | Resumen |
| [human-brain-little, interfaz](https://github.com/megidragon/human-brain-little/blob/main/docs/INTERFAZ.md) | Protocolo, sentidos, músculos y tiempos | Leída, junto con su código |
| [MyoSim](https://github.com/MyoHub/myo_sim) | Cuerpo humano con músculos para MuJoCo, licencia | Leída en parte |
| Prototipo propio con Wasmtime 48.0.12 | Velocidad, reproducibilidad y guardado | Comprobado con código |
| MuJoCo 4.2.0, `<attach>` | Unir varios modelos en una escena | Comprobado con código |

## Sin confirmar

- Compartir memoria CUDA entre CubeCL y otra librería.
- Entalpía de formación del NaOH disuelto.
- Si el modelo de elipsoide de MuJoCo incluye el término de masa añadida que depende de la aceleración. Importa para cuerpos livianos en agua.
- Si los "pasos" que informa UniLab son de control o de física.
