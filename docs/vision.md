# Visión y objetivos

## Qué es

Un motor base de entorno 3D que simula cierta física y comportamiento básico del mundo real, organizado en capas. Sobre ese entorno se entrenan distintas redes neuronales o "cerebros" que aprenden a controlar un cuerpo.

Ejemplos de lo que se quiere poder entrenar:

- Una figura humana que aprende a caminar, correr y saltar.
- Animales que aprenden a moverse como tales: gatos, perros, serpientes, gusanos, topos, peces.
- Organismos que modifican su medio: lombrices que excavan, hormigas que construyen un nido, plantas que extienden sus raíces.

## La idea central: capas

La separación en capas existe para **ahorrar recursos**. Para entrenar un pez hacen falta la física básica y el agua, nada más. Al no pagar por suelo, clima ni química, se pueden simular más cuerpos en paralelo y a mayor velocidad.

| Capa | Qué simula | Para qué sirve |
|---|---|---|
| **Base** | Gravedad, masa, fricción, contactos, articulaciones | Siempre activa. Alcanza para caminar, correr, saltar o reptar |
| **Suelo** | Terreno modificable: excavar, compactar, desmoronar | Lombrices, topos, raíces, hormigueros |
| **Agua** | Flotación, arrastre, corrientes, superficie | Peces, natación |
| **Atmósfera** | Viento, lluvia, temperatura, humedad | Perturbaciones, vuelo, clima que afecta a otras capas |
| **Química** | Calor, ignición y reacciones comunes, como sodio con agua | Fuego, materiales que reaccionan |

## Requisitos

### Funcionales

| ID | Requisito |
|---|---|
| R1 | Cada capa se activa o desactiva por simulación. Una capa inactiva no reserva memoria ni consume tiempo de cálculo |
| R2 | Las capas activas interactúan entre sí. Ejemplo: la lluvia humedece el suelo y apaga el fuego |
| R3 | Modo **sin renderizado**, que corre tan rápido como permita el hardware |
| R4 | Modo **con renderizado**, para ver la simulación |
| R5 | Velocidad configurable. La base es la del mundo real (1x), y se puede acelerar o ralentizar |
| R6 | Modo **por ticks**: avanzar paso a paso, para simulaciones demasiado pesadas para el tiempo real |
| R7 | Ejecución en **CPU o GPU**, elegible por configuración. El destino principal en GPU es **NVIDIA** |
| R8 | Muchos mundos independientes en paralelo dentro de un mismo proceso |
| R9 | Interfaz de entrenamiento: observaciones, acciones, recompensas, reinicio de episodios |
| R10 | Cuerpos definidos en archivos de datos, sin recompilar el motor |
| R11 | **Panel** para iniciar simulaciones y controlar los distintos experimentos |
| R12 | **Guardar estados** y volver a ellos, o continuar desde ellos en una simulación nueva |
| R13 | Límite de uso de CPU configurable en cada equipo |
| R14 | **Módulos** opcionales: importar cuerpos, capas, controles y herramientas hechos por otras personas, sin modificar el simulador |
| R15 | **Cerebros externos**: que otro programa sienta y mueva un cuerpo, también uno con músculos y nervios en sus posiciones reales |

### De calidad

| ID | Requisito |
|---|---|
| C1 | **La velocidad no altera la física.** Acelerar, ralentizar, pausar o renderizar cambia cuándo se calcula un paso, nunca su resultado |
| C2 | **Reproducible.** En CPU, la misma semilla da el mismo resultado bit a bit en la misma máquina, con cualquier cantidad de hilos |
| C3 | **Equivalencia CPU/GPU dentro de tolerancia.** No se exige igualdad bit a bit: el orden de las sumas en coma flotante varía en GPU |
| C4 | **Física contrastada.** Cada capa se valida contra soluciones analíticas o datos publicados, no solo "a ojo" |
| C5 | **Sin energía gratis.** Las redes explotan cualquier error del simulador. Masa y energía se vigilan con pruebas automáticas |

## Alcance

### Qué no se busca

- Precisión de ingeniería. No reemplaza a un software de dinámica de fluidos ni de química cuantitativa.
- Simular reacciones a escala molecular. La química trabaja con cantidades de sustancia, calor y velocidades efectivas.
- Un motor de videojuegos. El renderizado sirve para observar, no para producir imágenes realistas.
- Transferir políticas a robots reales. El diseño no lo impide, pero no es un objetivo ni se valida.

### Supuestos a confirmar

- La GPU NVIDIA de destino todavía no está definida. Para las pruebas hay un segundo equipo, con una **RTX 3060**. Hasta terminarlas se desarrolla solo para CPU, sin cerrar el paso a la GPU: ver [CPU y GPU](arquitectura.md#cpu-y-gpu).
- El entrenamiento se hace en Python y el motor en Rust. Ver [D7](decisiones.md#d7-entrenamiento-en-python-motor-en-rust).

## Criterios de éxito del proyecto

1. Un cuadrúpedo y un humanoide aprenden a caminar usando solo la capa base.
2. Un pez aprende a nadar hacia un objetivo con base y agua, y desactivar el resto de las capas mejora el rendimiento de forma medible.
3. Una lombriz avanza dentro de un suelo que conserva los túneles que ella excava.
4. La misma escena corre en CPU y en NVIDIA cambiando una opción de configuración.
5. Una política entrenada sin renderizado se puede observar a 1x, a cámara lenta y tick a tick, con la misma trayectoria.

## Entorno de desarrollo

Relevado el 2026-12-23:

| Componente | Valor | Consecuencia |
|---|---|---|
| CPU | Intel i7-13620H, 10 núcleos y 16 hilos, AVX2 | Buen banco de pruebas para el modo CPU. En este equipo se usa **como máximo el 50 %** (8 hilos) |
| GPU | Intel integrada (Raptor Lake-P), Vulkan 1.4 | **No ejecuta CUDA.** Sirve para probar kernels portables vía Vulkan |
| Suma atómica f32 en GPU | No disponible | El reparto de partículas a grilla necesita otra técnica |
| f64 en GPU | No disponible | Los kernels de GPU se escriben en f32 |
| RAM | 31 GiB, con unos 6 GiB libres al medir | Justa para compilar un visor y entrenar a la vez |
| Disco | 30 GB libres (92 % ocupado) | Ajustado para compilaciones de Rust con GPU y visor, más PyTorch |
| Rust | 1.100.1 | Cumple el mínimo de todas las dependencias evaluadas |
| Python | 3.15.2 | Conviene fijar una versión anterior con `uv` si alguna librería de RL aún no la soporta |
