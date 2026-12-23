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
