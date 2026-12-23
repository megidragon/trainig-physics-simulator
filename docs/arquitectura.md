# Arquitectura

Diseño general del motor. Una parte ya está construida y el resto es la dirección prevista. Donde hay diferencia, se indica.

Para usar el simulador, ver la [guía de uso](uso.md). Para modificarlo, la [guía de desarrollo](desarrollo.md).

**Construido:** `sim-core`, `sim-rigid`, `sim-air` (nivel V1), `sim-water` (nivel A0), `sim-soil` (nivel S1), `sim-brain`, `sim-tasks`, `sim-lab`, `sim-env`, `sim-panel`, `sim-cli` y `sim-py`, solo en CPU.

## Principios

1. **Se paga solo por lo que se usa.** Una capa inactiva no existe en memoria ni en el ciclo de cálculo.
2. **Lotes primero.** La unidad de trabajo son N mundos. Un solo mundo es el caso N = 1.
3. **Las capas no se conocen entre sí.** Se comunican por datos compartidos con significado físico. Agregar una capa no obliga a tocar las demás.
4. **El núcleo no sabe que existe un visor.** El renderizado lee copias del estado y nunca participa del cálculo.
5. **El tiempo simulado y el tiempo real están separados.** Ver [Tiempo](#tiempo).

## Organización en crates

```mermaid
graph TD
    nucleo[sim-core<br/>mundos, tiempo, planificador, estado]
    computo[sim-compute<br/>buffers y kernels CPU / GPU]
    rigido[sim-rigid<br/>capa base]
    suelo[sim-soil]
    agua[sim-water]
    aire[sim-air]
    quimica[sim-chem]
    cerebro[sim-brain<br/>cerebros externos]
    lab[sim-lab<br/>experimentos, sesiones, estados]
    env[sim-env<br/>tareas, observaciones, recompensas]
    py[sim-py<br/>módulo de Python]
    panel[sim-panel<br/>panel y visor 3D]
    cli[sim-cli<br/>ejecución sin visor]

    computo --> nucleo
    nucleo --> rigido
    nucleo --> suelo
    nucleo --> agua
    nucleo --> aire
    nucleo --> quimica
    nucleo --> cerebro
    rigido --> lab
    suelo --> lab
    agua --> lab
    aire --> lab
    quimica --> lab
    cerebro --> lab
    lab --> env
    env --> py
    lab --> panel
    lab --> cli
```

Las flechas indican "es usado por". Cada recuadro es un crate de un mismo workspace. Los [módulos](#módulos-y-conexiones) que añaden otras personas son otra cosa: no se compilan con el simulador.

- `sim-compute` es el único que conoce CubeCL. Si hay que reemplazarlo, el cambio queda contenido ahí.
- `sim-lab` es el único que elige el backend de la capa base. El panel y la línea de comandos no saben cuál es.
- `sim-py` usa `sim-lab` para mover un experimento sin entrenar, y `sim-env` para entrenar.
- `sim-panel` es el único que conoce la interfaz y el motor gráfico, para que sus dependencias no condicionen al resto. Entrenar en un servidor no requiere compilarlo.

## Capas y niveles de fidelidad

Activar una capa no es un sí o no: se elige **cuánta** física. Es la herramienta principal para ahorrar recursos.

| Capa | Nivel 0 | Nivel 1 | Nivel 2 | Nivel 3 |
|---|---|---|---|---|
| **Suelo** (S) | Terreno rígido | Fuerza resistiva | Vóxeles excavables | MPM |
| **Agua** (A) | Fuerzas por parte del cuerpo | Superficie y corrientes | Partículas | Fluido completo, como referencia |
| **Atmósfera** (V) | Viento constante | Perfil, turbulencia y clima | Aire en grilla | |
| **Química** (Q) | Desactivada | Reglas con balance de energía | Arrhenius y gases | |

El detalle y la justificación están en la investigación de cada capa: [suelo](investigacion/04-suelo.md), [agua](investigacion/05-agua.md), [viento](investigacion/06-atmosfera.md) y [química](investigacion/07-quimica.md).

### Qué necesita cada caso

| Criatura o escena | Base | Suelo | Agua | Atmósfera | Química |
|---|:---:|:---:|:---:|:---:|:---:|
| Humanoide, gato, perro | ● | S0 | | | |
| Caminar sobre arena | ● | S1 | | | |
| Serpiente | ● | S0 o S1 | | | |
| Pez | ● | | A0 | | |
| Lombriz, topo | ● | S2 | | | |
| Raíces, hormiguero | ● | S2 | | V1, opcional | |
| Incendio con lluvia | ● | S2 | A1 | V1 | Q1 |
| Sodio en agua | ● | | A1 | | Q1 |

## Cómo interactúan las capas

Tres canales, y ninguno más:

| Canal | Contenido | Ejemplo |
|---|---|---|
| **Medio** | Qué rodea a un punto: densidad, viscosidad, velocidad, temperatura, humedad | El agua declara densidad y corriente. La base pregunta sin saber quién responde |
| **Fuerzas** | Fuerza y torque acumulados por cuerpo en cada paso | Suelo, agua y viento suman la suya |
| **Intercambios** | Transferencias de masa, momento y calor entre capas | La lluvia entrega agua al suelo. El cuerpo empuja el agua |

Si nadie recibe un intercambio, se descarta. Por eso pedir lluvia sin suelo es válido.

Los intercambios llevan una contabilidad: lo que una capa entrega y otra recibe tiene que coincidir. Las pruebas automáticas lo verifican.

### Interfaz actual

De los tres canales, hoy existe el de **fuerzas**, que es el que necesita el viento:

```rust
pub trait Layer: Send {
    /// Avanza un paso y suma sus fuerzas a `wrench`.
    fn step(&mut self, ctx: &LayerContext, wrench: &mut WrenchBatch) -> Result<()>;
    fn reset(&mut self) {}
    /// Un mundo empieza otro intento: olvida lo que recuerde de él.
    fn restart(&mut self, world: usize) {}
    fn save(&self) -> Vec<u8> { Vec::new() }
    fn restore(&mut self, state: &[u8]) -> Result<()>;
}
```

Las llamadas son por lote completo, nunca por cuerpo ni por celda, así que el despacho dinámico no pesa.

Se amplía cuando una capa lo pida, no antes: la consulta del medio y los subpasos llegan con el agua (fase 4), y los intercambios con el suelo y la lluvia (fases 5 y 6).

**Los mundos se reinician por separado.** Cuando una tarea [se repite](experimentos.md#intentos), `RigidBackend::restart` devuelve a la postura inicial solo los que terminaron, y avisa a las capas y al control. Los demás siguen sin cambiar ni un bit. El entrenamiento (fase 2) usará lo mismo.

**Costo medido** con 256 humanoides en 8 hilos: con la capa apagada, el paso tarda un 0,7 % más que el motor solo, dentro del ruido de la medición. Con viento tarda un 87 % más, casi todo por leer y escribir los datos de cada cuerpo en cada tick. Se repite con `cargo run --release -p sim-lab --example costo_capas`.

### Orden de un paso

1. Aplicar las acciones de los controladores.
2. Las capas consultan el medio y calculan fuerzas.
3. La capa base integra cuerpos y contactos con esas fuerzas.
4. Las capas reciben la reacción de los cuerpos y avanzan su propio estado.
5. Se resuelven los intercambios.
6. Se calculan observaciones, recompensas y fines de episodio.

El acoplamiento es **explícito**: cada capa ve el estado del paso anterior. Es simple y barato, pero puede oscilar cuando un cuerpo liviano está dentro de un medio denso. El caso típico es la masa añadida del agua. Se mitiga con integradores implícitos y subpasos, y la fase 4 incluye una prueba específica de estabilidad.

## Tiempo

Hay cuatro conceptos distintos, y mezclarlos es un error clásico:

| Concepto | Qué es | ¿Cambia la física? |
|---|---|---|
| **`dt`** | Duración simulada de un paso | **Sí.** Fijo durante la simulación |
| **Velocidad** | Cuántos segundos simulados por segundo real | No. Solo regula la espera entre pasos |
| **Subpasos** | Divisiones internas de una capa | Sí. Los define cada capa |
| **Frecuencia de control** | Cada cuántos pasos decide la red | Sí, para el aprendizaje |

Modos de avance:

| Modo | Comportamiento |
|---|---|
| **Ritmo** | Mantiene una velocidad pedida: 0,1x, 1x, 10x |
| **Libre** | Sin esperas. Es el modo de entrenamiento |
| **Ticks** | Avanza N pasos cuando se le pide |

Cada simulación abierta corre en su propio hilo, con su ritmo. En pausa no consume CPU.

Si el equipo no alcanza la velocidad pedida, la simulación **se atrasa y lo informa**. Nunca agranda `dt` para compensar, porque eso cambiaría la física sin avisar.

Las raíces y otros procesos lentos usan un **reloj biológico** con su propio factor. Un día de crecimiento puede transcurrir en segundos sin acelerar la gravedad.

## CPU y GPU

**Hoy la simulación corre solo en CPU.** Hay [kernels que corren en la GPU](investigacion/02-cpu-gpu.md#resultado-de-la-prueba-p2), pero ninguna capa los usa todavía. Para que NVIDIA no obligue a rehacer lo anterior:

- La capa base está detrás de un único contrato, `RigidBackend`. Ni las capas, ni los experimentos, ni el panel nombran a MuJoCo.
- Los datos que cruzan ese contrato son arreglos f32 contiguos, `[mundo × cuerpo]`, listos para copiarse o compartirse con una GPU.
- Los números al azar se calculan a partir de `(semilla, mundo, tick)`, sin estado interno. Dan lo mismo en cualquier orden, también en miles de hilos de GPU.

El backend se elegirá al crear la simulación:

| Componente | CPU | NVIDIA | Otra GPU, vía Vulkan |
|---|---|---|---|
| Capa base | MuJoCo | MuJoCo Warp o Nexus, [a decidir](decisiones.md#d4-backend-nvidia-de-la-capa-base) | No previsto |
| Capas propias | CubeCL en CPU o rayon | CubeCL en CUDA | CubeCL en Vulkan, para desarrollo |
| Memoria compartida con Python | NumPy | DLPack | No previsto |

Reglas:

- En modo NVIDIA **ningún dato vuelve a la CPU durante un paso**. Solo se copia lo que pide el visor o un guardado.
- No se mezclan dispositivos dentro de una simulación. El modo mixto simula en CPU y aprende en GPU.
- La GPU se compara con la CPU mediante **pruebas de paridad**: misma escena, diferencia dentro de una tolerancia en trayectorias cortas, y estadísticas equivalentes en las largas. Los sistemas con contactos son caóticos y divergen aunque ambos sean correctos.

## Datos

- **Disposición:** un arreglo por campo, con todos los mundos contiguos: `[campo][mundo × elemento]`.
- **Volúmenes** (suelo, calor, sustancias): grilla dispersa por bloques, compartida entre suelo y química. El espacio intacto no ocupa memoria.
- **Coordenadas** locales a cada mundo, para conservar precisión en f32.
- **Materiales:** una sola tabla para todas las capas, con densidad, fricción, conductividad, inflamabilidad y demás. Se define en archivos de datos.
- **Cuerpos:** formato MJCF, el de MuJoCo, que evita inventar uno y permite aprovechar modelos existentes.
- **Aleatoriedad:** cada mundo y cada capa derivan su generador de `(semilla, mundo, capa)`. Activar una capa no altera los números que recibe otra.

## Módulos y conexiones

**Construidos el catálogo, los módulos de archivos y la conexión; el código aislado, diseñado.** El detalle está en [Módulos](modulos.md).

Hay tres formas de extender el simulador, según qué se quiera añadir:

| Vía | Para qué | Dónde se ejecuta |
|---|---|---|
| **Archivos** | Cuerpos, experimentos y nervios | No es código |
| **Código aislado** | Capas, controles, medidores y herramientas de otras personas | Dentro del simulador, en WebAssembly |
| **Conexión** | Cerebros y programas propios | En otro proceso, por turnos |

Las tres usan los mismos **canales**: nombres estables para cada articulación, sensor, músculo, motor y medida. Las capas, los controles y los medidores incluidos ya pasan por el **catálogo** de `sim-lab`, el mismo que usarán los módulos, para que no haya dos mecanismos que mantener. Cada pieza se describe a sí misma, y el lector de experimentos y el panel trabajan solo con esa descripción. La conexión con [cerebros](cerebros.md) ya está construida, como un control más.

```mermaid
graph LR
    archivos[Módulo<br/>descripción, modelos, código] --> catalogo[Catálogo]
    incluidas[Capas incluidas] --> catalogo
    catalogo --> sim[Simulación]
    sim <-->|canales y nervios| cerebro[Cerebro externo]
    catalogo -->|parámetros y medidas| panel[Panel]
```

## Estados guardados

Un archivo `.simestado` permite continuar **exactamente igual** que si no se hubiera parado. Contiene:

- El estado completo de todos los mundos y de cada capa, el tick y la semilla.
- El modelo compilado y la configuración del experimento. Funciona aunque los archivos originales cambien o se borren.
- Una suma de verificación. Un archivo dañado o cortado se rechaza al abrirlo.

Se escribe primero en un archivo temporal, así que una interrupción no deja un estado a medias, y nunca reemplaza a otro.

**Límite:** depende de la versión de MuJoCo. Al actualizarla, los estados anteriores se rechazan con un mensaje claro, en lugar de cargarse mal.

## Panel y visor

El panel es una aplicación de escritorio. Cada simulación publica copias de su estado unas 60 veces por segundo y el panel dibuja la última: si dibujar es lento, la simulación no espera.

Muestra uno o varios mundos elegidos, no los miles que se entrenan. Hoy dibuja cuerpos, también los hechos con mallas, relieves del suelo y tendones. Las mallas se copian una sola vez a la tarjeta gráfica, y en cada imagen solo viajan las posiciones. Fuerzas, contactos y campos (temperatura, humedad, compactación) se agregan con las capas que los necesiten.

Una simulación observada y otra sin visor, con la misma semilla, dan **el mismo resultado** en CPU. Es una prueba automática, igual que cambiar la velocidad o pausar.

## Límite de CPU

`simulador.local.toml` fija el porcentaje máximo para todo el proceso. No reduce solo la cantidad de hilos: restringe los procesadores que el sistema operativo puede asignarle. Así el tope se cumple aunque haya varios experimentos abiertos.

Se elige primero un hilo por núcleo físico, que rinde más que ocupar los dos hilos de un mismo núcleo.
