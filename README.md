# Simulador

[![Integración continua](https://github.com/megidragon/trainig-physics-simulator/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/megidragon/trainig-physics-simulator/actions/workflows/ci.yml)

Motor de simulación 3D por capas, pensado como campo de aprendizaje para redes neuronales que controlan cuerpos: humanoides que caminan, peces que nadan, lombrices que excavan.

Cada fenómeno físico (suelo, agua, clima, química) es una capa independiente. Una simulación activa solo las que necesita, y las que no usa no consumen recursos.

**Estado:** funciona en CPU, con la capa base y las de viento, agua y arena. Un panel permite iniciar experimentos, observarlos y guardar estados. La primera red ya aprendió a sostener un péndulo. Faltan criaturas que caminen y naden, el resto de las capas y NVIDIA: ver el [plan](docs/plan.md).

![Panel con 16 cuadrúpedos en marcha](docs/imagenes/panel.webp)

## Qué hace hoy

- Simula muchos mundos a la vez en CPU, con cuerpos articulados, contactos, fricción, viento, agua y arena.
- Permite tener varios experimentos abiertos, cada uno a su velocidad: cámara lenta, tiempo real, sin límite o tick a tick.
- Guarda estados completos y continúa desde ellos con resultado idéntico, bit a bit.
- Se conecta con un cerebro que vive en otro programa, y repite sus sesiones sin él.
- Mide si una tarea se logró, como llevar un objeto a su destino, y la repite sola contando los aciertos.
- Importa cuerpos y experimentos de otras personas, desde una carpeta, un `.zip` o GitHub, y [los une](docs/experimentos.md#agrega) en una misma escena.
- Se maneja [desde Python](docs/investigacion/03-aprendizaje.md#usar-el-módulo), en Linux, con recompensas y reinicios por mundo para entrenar redes.
- [Entrena redes](docs/investigacion/03-aprendizaje.md#entrenar-una-red) con PPO: un péndulo aprende a sostenerse en unos segundos, sin tarjeta gráfica.
- Da el mismo resultado con cualquier velocidad y cantidad de hilos, con visor o sin él.

## Inicio rápido

Hace falta Linux o Windows de 64 bits (x86_64), Git, `curl`, un compilador de C y [Rust](https://rustup.rs) 1.95 o posterior. El panel necesita además una tarjeta gráfica con Vulkan; sirve una integrada. En Windows, los comandos se escriben en Git Bash: ver la [instalación](docs/uso.md#instalación).

1. Descargar el proyecto:

   ```bash
   git clone https://github.com/megidragon/trainig-physics-simulator.git
   ```

2. Entrar en su carpeta. Todo lo demás se ejecuta desde ahí:

   ```bash
   cd trainig-physics-simulator
   ```

3. Instalar MuJoCo, el motor de cuerpos rígidos, dentro del proyecto:

   ```bash
   scripts/instalar-mujoco.sh
   ```

4. Abrir el panel. La primera vez compila durante unos minutos:

   ```bash
   cargo run --release --bin simulador
   ```

También se puede simular sin ventana, a la máxima velocidad:

```bash
cargo run --release --bin simulador-cli -- experimentos/06-humanoide.toml --segundos 60 --mundos 256
```

La [guía de uso](docs/uso.md) explica el panel, los estados guardados, cómo limitar el uso de CPU y qué hacer si algo falla.

## Experimentos incluidos

| Experimento | Qué muestra |
|---|---|
| Caída libre | Cinco formas que caen, rebotan y ruedan |
| Plano inclinado | La fricción decide qué bloque resbala |
| Péndulo doble | Caos con energía constante |
| Pelotas en el viento | El mismo viento sobre tres masas distintas |
| Turbulencia y ráfagas | Las mismas pelotas con un viento que cambia con la altura y a golpes |
| Cuadrúpedo al trote | Marcha con un ritmo fijo, sin red neuronal |
| Humanoide sin entrenar | Movimientos al azar: el punto de partida del aprendizaje |
| Cerebro externo | Un humanoide movido por otro programa. Incluye uno de ejemplo en Python |
| Llevar un cubo | Un brazo que toma un cubo y lo deja en una bandeja, una y otra vez, contando los aciertos |
| Flotación y corriente | Tres esferas en el agua: una flota, otra queda suspendida y otra se hunde |
| Objetos en la arena | Bolas y placas que se hunden según su peso y su ángulo, y una bola enterrada que sale sola al arrastrarla |
| Brazo con músculos | Huesos y seis músculos que levantan una pesa |
| Carro con péndulo, saltador, serpiente y pez | Cuerpos para entrenar, movidos con un ritmo fijo |
| Péndulo en equilibrio | El mismo carro, movido por una red que aprendió a sostener el péndulo |

Son archivos de texto. Para crear uno propio no hace falta programar ni compilar: ver [Crear experimentos](docs/experimentos.md).

## Documentación

**Para usarlo**

| Documento | Contenido |
|---|---|
| [Guía de uso](docs/uso.md) | Instalación, panel, estados guardados, ejecución sin visor, límite de CPU y problemas frecuentes |
| [Crear experimentos](docs/experimentos.md) | Ejemplo completo y referencia de todas las opciones |
| [Conectar un cerebro](docs/cerebros.md) | Que otro programa sienta y mueva el cuerpo: ejemplo, nervios, canales y protocolo |
| [Usarlo desde Python](docs/investigacion/03-aprendizaje.md#usar-el-módulo) | Avanzar miles de mundos y leer lo que sienten con NumPy. Solo en Linux |

**Para modificarlo**

| Documento | Contenido |
|---|---|
| [Guía de desarrollo](docs/desarrollo.md) | Organización del código, cómo agregar una capa, pruebas, formatos y convenciones |
| [Módulos](docs/modulos.md) | Importar y compartir cuerpos y experimentos. Las capas de otras personas, en construcción |
| [Contratos de los módulos](docs/modulos-contratos.md) | Formatos y funciones, para quien los programe |
| [Arquitectura](docs/arquitectura.md) | Capas, niveles de fidelidad, tiempo, CPU y GPU |
| [Decisiones](docs/decisiones.md) | Qué se eligió, por qué, y qué haría cambiar cada decisión |

**Hacia dónde va**

| Documento | Contenido |
|---|---|
| [Visión y objetivos](docs/vision.md) | Qué se quiere construir, requisitos, alcance y criterios de éxito |
| [Plan de acción](docs/plan.md) | Fases, criterios de salida, riesgos y próximos pasos |
| [Tareas](docs/tareas.md) | Qué puede tomar cada persona o agente, ordenado por dependencias |
| Investigación | [Motores de cuerpos rígidos](docs/investigacion/01-motores-rigidos.md), [CPU y GPU](docs/investigacion/02-cpu-gpu.md), [aprendizaje](docs/investigacion/03-aprendizaje.md), [suelo](docs/investigacion/04-suelo.md), [agua](docs/investigacion/05-agua.md), [viento y clima](docs/investigacion/06-atmosfera.md), [química](docs/investigacion/07-quimica.md), [módulos](docs/investigacion/08-modulos.md), [cerebro real](docs/investigacion/09-cerebro-real.md) y [fuentes](docs/investigacion/fuentes.md) |

## Licencia

Copyright 2026 megidragon. Se distribuye con la [licencia Apache 2.0](LICENSE): se puede usar, modificar y redistribuir, también con fines comerciales, si se conservan la licencia y los avisos de autoría. Se ofrece sin garantías.

El modelo [`humanoide.xml`](modelos/humanoide.xml) es de DeepMind Technologies Limited y también usa Apache 2.0. MuJoCo no está incluido: se descarga al instalar, con su propia licencia. El resto de los componentes está en la [guía de desarrollo](docs/desarrollo.md#licencias).
