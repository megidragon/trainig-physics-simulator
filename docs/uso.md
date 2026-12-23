# Guía de uso

Cómo instalar el simulador, manejar el panel, guardar estados y ejecutar experimentos sin visor. Para usarlo no hace falta saber programar.

- [Instalación](#instalación)
- [Primeros pasos](#primeros-pasos)
- [El panel](#el-panel)
- [Estados guardados](#estados-guardados)
- [Ejecutar sin visor](#ejecutar-sin-visor)
- [Limitar el uso de CPU](#limitar-el-uso-de-cpu)
- [Problemas frecuentes](#problemas-frecuentes)

Para crear experimentos propios, ver [Crear experimentos](experimentos.md). Para que otro programa mueva el cuerpo, [Conectar un cerebro](cerebros.md).

## Instalación

Funciona en **Linux y Windows de 64 bits (x86_64)**. Hace falta:

| Requisito | Para qué | Cómo comprobarlo |
|---|---|---|
| Rust 1.95 o posterior | Compilar | `rustc --version` |
| Compilador de C y `curl` | Compilar y descargar MuJoCo | `cc --version`, o `gcc --version` en Windows |
| Tarjeta gráfica con Vulkan, sirve una integrada | El panel. No hace falta para ejecutar sin visor | Abrir el panel |
| Unos 5 GB libres | Archivos de compilación | `df -h .` |

En Ubuntu, lo que no es Rust se instala con:

```bash
sudo apt install git build-essential curl mesa-vulkan-drivers libxkbcommon-x11-0
```

En Windows se usan [Git](https://git-scm.com/download/win), que trae `curl` y **Git Bash**, y GCC de [WinLibs](https://winlibs.com). Todos los comandos de esta documentación se escriben en Git Bash.

Rust se instala desde [rustup.rs](https://rustup.rs). En Windows se elige la variante de GNU, la única probada:

```bash
rustup default stable-x86_64-pc-windows-gnu
```

Con todo listo, se descarga el proyecto:

```bash
git clone https://github.com/megidragon/trainig-physics-simulator.git
```

Después, una sola vez y desde la carpeta del proyecto, se descarga MuJoCo, el motor de cuerpos rígidos. Son 28 MB, se verifica su integridad y queda en `vendor/`, sin tocar el resto del sistema:

```bash
scripts/instalar-mujoco.sh
```

## Primeros pasos

1. Abrir el panel, **siempre desde la carpeta del proyecto**. La primera vez compila durante unos minutos; las siguientes abre enseguida.

   ```bash
   cargo run --release --bin simulador
   ```

2. Elegir «Cuadrúpedo al trote» en la lista de la izquierda y pulsar **Iniciar simulación**.
3. Arrastrar sobre la escena para girar la vista y usar la rueda para acercarse.
4. Pulsar la barra espaciadora para pausar, y la flecha derecha para avanzar de a un tick.
5. Escribir un nombre en «Estados guardados» y pulsar **Guardar**. Continuar un rato y después pulsar **Volver aquí**: todo regresa a ese instante.

![Panel con 16 cuadrúpedos en marcha](imagenes/panel.webp)

### Algunas palabras

| Palabra | Significado |
|---|---|
| **Experimento** | Qué se simula: un cuerpo, sus condiciones iniciales y las capas activas. Es un archivo |
| **Simulación** | Un experimento en marcha. Puede haber varias abiertas |
| **Mundo** | Una copia independiente del experimento. Todos los mundos de una simulación avanzan juntos, pero no interactúan |
| **Tick** | El paso más corto de la simulación, de 1 a 5 milésimas de segundo en los experimentos incluidos |
| **Capa** | Un fenómeno físico que se puede activar o no. Hoy existe el viento; suelo, agua y química están en el [plan](plan.md) |

## El panel

### Izquierda: elegir y configurar

<img src="imagenes/configurar.webp" alt="Lista de experimentos y sus valores" width="300">

Los cambios valen para la próxima simulación que se inicie. No modifican el archivo ni las simulaciones abiertas.

| Valor | Qué hace |
|---|---|
| **Mundos** | Cuántas copias se simulan a la vez |
| **Semilla** | La misma semilla repite exactamente la misma simulación |
| **Hilos** | Cuántos hilos de CPU usa. No cambia el resultado, solo la velocidad |
| **Tick** | Con «propio» se reemplaza la duración que indica el modelo. Más corto es más preciso y más lento |
| **Variación** | Cuánto difieren los mundos al empezar: primero la postura, después la velocidad |
| **Control** | Qué mueve los motores: nada, órdenes al azar, el ritmo fijo del experimento o [un cerebro](cerebros.md). Debajo aparecen sus valores |
| **Capas** | Qué fenómenos se simulan. Cada capa disponible tiene una casilla y, al activarla, sus valores. Cuerpos rígidos está siempre |

**Añadir otra igual** suma la misma capa con sus propios valores, por ejemplo un segundo viento en otra dirección. Al desactivar una capa agregada así, desaparece de la lista.

Las capas se eligen antes de iniciar. Para cambiarlas hay que iniciar otra simulación.

Los números se cambian arrastrando sobre ellos, o con un clic para escribirlos. **Restaurar valores** vuelve a los del archivo. **Recargar** relee la carpeta después de agregar o editar un experimento.

#### Importar módulos

**Módulos…** trae cuerpos y experimentos de otras personas:

1. Escribir la ruta de una carpeta o de un `.zip`, o pegar una dirección de GitHub. También se puede soltar el archivo sobre la ventana.
2. **Revisar** muestra quién lo hizo, su licencia y qué trae, sin instalar nada.
3. **Instalar** lo agrega. Sus experimentos aparecen debajo de los propios, listos para iniciar.

Para probarlo, el proyecto incluye uno de ejemplo: `ejemplos/modulo`. **Quitar…**, en la misma ventana, borra uno instalado. Los estados ya guardados se siguen pudiendo abrir. Cómo crear uno está en [Módulos](modulos.md#crear-uno).

#### Mirar lo que simula otro programa

Mientras otro programa simula sin ventana, por ejemplo al entrenar un cerebro, se puede ver cómo va:

1. Quien la inicia le pone un nombre con [`--en-vivo`](#ejecutar-sin-visor).
2. Ese nombre aparece en el panel, arriba a la izquierda, en **En marcha**. Un clic abre su pestaña.

Solo se mira: no se puede pausar ni guardar desde ahí, y el resultado es el mismo con el panel abierto o cerrado. Cerrar la pestaña no la detiene. Si el mismo nombre pasa a otro experimento, la pestaña lo sigue.

También se puede abrir el panel directamente en ella:

```bash
cargo run --release --bin simulador -- --en-vivo NOMBRE
```

El panel y el otro programa se encuentran por la carpeta `en-vivo/`, así que tienen que usar la misma copia del simulador.

### Centro: ver y controlar

Cada simulación abierta tiene su **pestaña**. Todas siguen corriendo aunque no se vean, cada una a su ritmo. Cerrar una pestaña descarta la simulación sin guardarla.

| Control | Qué hace | Tecla |
|---|---|---|
| **Pausar / Continuar** | En pausa no consume CPU | Espacio |
| **Avanzar** | Pausa y avanza la cantidad de ticks indicada al lado | → avanza uno |
| **Reiniciar** | Vuelve al instante cero, con la misma semilla | |
| **Velocidad** | De 0,05x a 20x. A 1x, un segundo simulado dura un segundo real | |
| **Sin límite** | Tan rápido como permita el equipo | |
| **Mundo** | Cuál se mide y se sigue con la cámara | |
| **Mostrar** | Cuántos mundos se dibujan. Los demás se simulan igual | |
| **Seguir con la cámara** | La vista acompaña al cuerpo cuando se desplaza | |
| **Encuadrar** | Vuelve a centrar la escena | |

La cámara se maneja con el ratón sobre la escena:

| Acción | Resultado |
|---|---|
| Arrastrar | Girar |
| Mayús + arrastrar, o arrastrar con el botón derecho | Desplazar |
| Rueda | Acercar o alejar |
| Doble clic | Encuadrar |

El suelo está cuadriculado para dar la escala: las líneas finas están cada 10 cm, las medianas cada metro y las gruesas cada 10 metros.

**La velocidad nunca cambia la física.** Acelerar, pausar o mirar solo cambia cuándo se calcula cada tick, no su resultado. Si el equipo no alcanza la velocidad pedida, la simulación va más lenta y el panel lo avisa.

### Derecha: medir

Muestra el tiempo simulado, los ticks, la velocidad lograda, los pasos por segundo sumando todos los mundos y los contactos activos. Si el experimento define [medidas](experimentos.md#medidasnombre), también aparecen, como si una tarea se logró. Si la tarea [se repite](experimentos.md#intentos), se ve qué intento está en curso y cuántos salieron bien. Debajo hay tres gráficos con la historia reciente:

- **Altura del centro de masa** y **rapidez**, del primer cuerpo del mundo elegido.
- **Energía del mundo**, cinética más potencial. Sirve para detectar problemas: sin motores ni viento, no debería aumentar nunca.

Al pasar el ratón por un gráfico se lee el valor en ese punto.

## Estados guardados

<img src="imagenes/estados.webp" alt="Un estado guardado con sus acciones" width="319">

Un estado contiene todo lo necesario para seguir desde ese instante: todos los mundos, el modelo y la configuración. La simulación continúa **exactamente igual** que si no se hubiera parado.

| Acción | Qué hace |
|---|---|
| **Guardar** | Guarda el instante actual. Sin nombre, usa el tiempo simulado. Si el nombre ya existe, agrega un número en lugar de reemplazar |
| **Volver aquí** | Lleva la simulación abierta a ese instante. Requiere que tenga la misma configuración con la que se guardó |
| **Abrir aparte** | Abre el estado en pausa, como una simulación nueva. Funciona siempre |
| **Repetir** | Solo en las sesiones de [un cerebro](cerebros.md#guardar-repetir-y-continuar): las reproduce desde el principio, sin él. Reemplaza a «Volver aquí» |
| **Borrar…** | Elimina el archivo, después de confirmar. No se puede deshacer |

La lista muestra los estados del experimento que se está viendo o, si no hay ninguno abierto, los del elegido a la izquierda.

Son archivos `.simestado` dentro de `estados/`, en una carpeta por experimento. Se pueden copiar a otro equipo que use la misma versión de MuJoCo. No dependen de los archivos originales: siguen funcionando aunque el modelo o el experimento cambien o se borren.

## Ejecutar sin visor

Para simular a la máxima velocidad, sin ventana:

```bash
cargo run --release --bin simulador-cli -- experimentos/06-humanoide.toml --segundos 60 --mundos 256
```

| Opción | Qué hace |
|---|---|
| `--segundos N` | Tiempo a simular. Por defecto, 10 |
| `--ticks N` | Cantidad de ticks, en lugar de segundos |
| `--intentos N` | Hasta terminar N intentos, si la tarea [se repite](experimentos.md#intentos). Cada 10 muestra cómo va |
| `--mundos N` | Reemplaza la cantidad de mundos del experimento |
| `--semilla N` | Reemplaza la semilla |
| `--direccion EQUIPO:PUERTO` | Dónde escucha el cerebro, en lugar de lo que diga el experimento. Permite tener varios a la vez |
| `--guardar NOMBRE` | Guarda el estado final, que después se puede abrir en el panel |
| `--en-vivo NOMBRE` | Deja [verla en el panel](#mirar-lo-que-simula-otro-programa) mientras dura |
| `--canales` | Muestra todo lo que se puede sentir y mover en ese experimento, sin simular |
| `--repetir` | Repite la sesión de un cerebro desde su estado guardado, sin él |

En lugar de un experimento se puede indicar un estado, para continuarlo:

```bash
cargo run --release --bin simulador-cli -- experimentos/03-pendulo.toml --segundos 60 --guardar minuto
```

```bash
cargo run --release --bin simulador-cli -- estados/péndulo-doble/minuto.simestado --segundos 60
```

Los [módulos](modulos.md#importar-un-módulo) también se pueden importar desde aquí. Antes de instalar, pregunta:

```bash
cargo run --release --bin simulador-cli -- modulo instalar ejemplos/modulo
```

```bash
cargo run --release --bin simulador-cli -- ejemplo/tentetieso --segundos 10
```

Al terminar muestra la velocidad alcanzada, el centro de masa y la energía del mundo 0, y la altura media y mínima entre todos los mundos.

## Limitar el uso de CPU

El simulador usa todos los hilos disponibles, salvo que se le ponga un tope. Para eso se crea `simulador.local.toml` en la carpeta del proyecto:

```toml
# Porcentaje máximo, sumando todas las simulaciones abiertas
cpu_maximo = 50
```

- **Solo funciona en Linux.** En Windows, un tope menor que 100 da un error.
- **Vale solo para ese equipo.** Git ignora el archivo, así que no se copia a los demás.
- Se lee al arrancar, **de la carpeta desde la que se ejecuta**. Si se lanza desde otra carpeta, no hay límite.
- El panel muestra el resultado debajo de «Iniciar simulación». Por ejemplo: «Usa hasta 8 de los 16 hilos de este equipo».

No afecta a la compilación. Para limitarla también, se agrega `-j` con la cantidad de hilos:

```bash
cargo run --release -j 8 --bin simulador
```

## Problemas frecuentes

| Mensaje o síntoma | Causa y solución |
|---|---|
| «no se encontró MuJoCo» al compilar | Falta ejecutar `scripts/instalar-mujoco.sh` |
| «no se encontró la carpeta «experimentos»» | El panel se abrió desde otra carpeta. Hay que ejecutarlo desde la del proyecto |
| «error while loading shared libraries: libmujoco.so» | Se movió el ejecutable fuera de `target/`, o se borró `vendor/`. Conviene usar siempre `cargo run` |
| «no hay aceleración gráfica disponible», o la ventana no abre | Falta el controlador de Vulkan. `simulador-cli` funciona igual |
| «Experimento ignorado» | El archivo tiene un error. El aviso indica la línea y qué se esperaba |
| «Ignorado, módulo…» | Ese módulo tiene un error, y el aviso dice cuál. Los demás funcionan |
| «falta el módulo…» | El experimento usa piezas de un módulo que no está instalado |
| «trae código» | Todavía no se admiten módulos con código |
| «No se alcanza la velocidad pedida» | Bajar la velocidad o la cantidad de mundos. Con un cerebro lento es lo normal. El resultado es correcto, solo tarda más |
| «mundos dieron valores inválidos» | La simulación se volvió inestable. Usar un tick más corto o fuerzas menores. Los resultados de esos mundos no sirven |
| «Volver aquí» aparece desactivado | El estado se guardó con otra configuración. Usar «Abrir aparte» |
| «el estado se guardó con MuJoCo…» | Se actualizó MuJoCo desde entonces, y los estados anteriores no se pueden abrir |
| «no se pudo conectar con el cerebro» | Hay que ponerlo en marcha antes. Ver [Conectar un cerebro](cerebros.md#problemas-frecuentes) |
| Un estado no aparece en la lista | Solo se ven los del experimento elegido. Si ese experimento ya no existe, se puede continuar con `simulador-cli` |
