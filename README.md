# Simulador

Motor de simulación 3D por capas, pensado como campo de aprendizaje para redes neuronales que controlan cuerpos: humanoides que caminan, peces que nadan, lombrices que excavan.

Cada fenómeno físico (suelo, agua, clima, química) es una capa independiente. Una simulación activa solo las que necesita, y las que no usa no consumen recursos.

**Estado:** funciona en CPU, con la capa base y una primera capa de viento. Un panel permite iniciar experimentos, observarlos y guardar estados. Faltan el entrenamiento, el resto de las capas y NVIDIA: ver el [plan](docs/plan.md).

![Panel con 16 cuadrúpedos en marcha](docs/imagenes/panel.webp)

## Inicio rápido

En Linux, con Rust 1.95 o posterior y un compilador de C:

```bash
scripts/instalar-mujoco.sh
```

```bash
cargo run --release --bin simulador
```

La [guía de uso](docs/uso.md) explica la instalación completa, el panel, los estados guardados, la ejecución sin visor y qué hacer si algo falla.

## Qué hace hoy

- Simula muchos mundos a la vez en CPU, con cuerpos articulados, contactos, fricción y viento.
- Permite tener varios experimentos abiertos, cada uno a su velocidad: cámara lenta, tiempo real, sin límite o tick a tick.
- Guarda estados completos y continúa desde ellos con resultado idéntico, bit a bit.
- Da el mismo resultado con cualquier velocidad y cantidad de hilos, con visor o sin él.

## Documentación

**Para usarlo**

| Documento | Contenido |
|---|---|
| [Guía de uso](docs/uso.md) | Instalación, panel, estados guardados, ejecución sin visor, límite de CPU y problemas frecuentes |
| [Crear experimentos](docs/experimentos.md) | Ejemplo completo y referencia de todas las opciones |

**Para modificarlo**

| Documento | Contenido |
|---|---|
| [Guía de desarrollo](docs/desarrollo.md) | Organización del código, cómo agregar una capa, pruebas, formatos y convenciones |
| [Arquitectura](docs/arquitectura.md) | Capas, niveles de fidelidad, tiempo, CPU y GPU |
| [Decisiones](docs/decisiones.md) | Qué se eligió, por qué, y qué haría cambiar cada decisión |

**Hacia dónde va**

| Documento | Contenido |
|---|---|
| [Visión y objetivos](docs/vision.md) | Qué se quiere construir, requisitos, alcance y criterios de éxito |
| [Plan de acción](docs/plan.md) | Fases, criterios de salida, riesgos y próximos pasos |
| Investigación | [Motores de cuerpos rígidos](docs/investigacion/01-motores-rigidos.md), [CPU y GPU](docs/investigacion/02-cpu-gpu.md), [aprendizaje](docs/investigacion/03-aprendizaje.md), [suelo](docs/investigacion/04-suelo.md), [agua](docs/investigacion/05-agua.md), [viento y clima](docs/investigacion/06-atmosfera.md), [química](docs/investigacion/07-quimica.md) y [fuentes](docs/investigacion/fuentes.md) |
