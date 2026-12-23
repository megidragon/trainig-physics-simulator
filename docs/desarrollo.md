# Guía de desarrollo

Para quien vaya a modificar el simulador o agregarle capas. El porqué del diseño está en [Arquitectura](arquitectura.md) y [Decisiones](decisiones.md).

- [Comandos](#comandos)
- [Integración continua](#integración-continua)
- [Organización del código](#organización-del-código)
- [Qué pasa en cada tick](#qué-pasa-en-cada-tick)
- [Reglas que no se pueden romper](#reglas-que-no-se-pueden-romper)
- [Agregar una capa](#agregar-una-capa)
- [Agregar el backend de NVIDIA](#agregar-el-backend-de-nvidia)
- [Pruebas](#pruebas)
- [Formato de los estados](#formato-de-los-estados)
- [Convenciones](#convenciones)
- [Mantenimiento](#mantenimiento)

## Comandos

La instalación es la de la [guía de uso](uso.md#instalación). Todo se compila con `--release`: sin optimizar, la física es demasiado lenta, y tener dos perfiles ocuparía varios GB más.

| Tarea | Comando |
|---|---|
| Abrir el panel | `cargo run --release --bin simulador` |
| Todas las pruebas | `cargo test --release --workspace` |
| Pruebas de un crate | `cargo test --release -p sim-lab` |
| Formato | `cargo fmt` |
| Clippy, que tiene que quedar sin avisos | `cargo clippy --release --workspace --all-targets` |
| Documentación del código, en el navegador | `cargo doc --release --workspace --no-deps --open` |
| Medir el rendimiento de la base | `cargo run --release -p sim-rigid --example p1_lotes modelos/humanoide.xml` |
| Medir cuánto cuesta una capa | `cargo run --release -p sim-lab --example costo_capas` |
| Medir los kernels en la CPU y en la GPU | `cargo run --release -p sim-compute --example p2_kernels` |
| Entrenar el péndulo | `.venv/bin/python entrenamiento/entrenar.py pendulo`, con [PyTorch instalado](investigacion/03-aprendizaje.md#entrenar-una-red) |
| Fotografiar una escena o una sesión grabada, sin abrir ventanas | `cargo run --release -p sim-panel --example foto -- experimentos/11-musculos.toml foto.png --en 0,0.6,1.2` |

Los comandos con `--workspace` compilan también `sim-compute`. En Linux, la primera vez descarga LLVM: 44 MB, que ocupan 320 MB en `~/.local/share/tracel`.

`simulador.local.toml` no limita a las pruebas ni a la compilación. Para usar solo una parte de la CPU, se antepone `taskset` con los hilos permitidos y se indica `-j`:

```bash
taskset -c 0-7 cargo test --release --workspace -j 8
```

## Integración continua

El [flujo de GitHub Actions](../.github/workflows/ci.yml) comprueba cada envío al repositorio y las propuestas de cambio a `main`. La [insignia del README](https://github.com/megidragon/trainig-physics-simulator/actions/workflows/ci.yml) muestra el resultado de `main`. Para revisar una rama, abre su ejecución en la pestaña **Actions** y busca el primer paso que falló.

Se usa Ubuntu 24.04 con Rust 1.95.0 y las versiones de `Cargo.lock`. El instalador comprueba la descarga de MuJoCo. Mesa proporciona Vulkan por software con Lavapipe para ejecutar las pruebas del panel sin una tarjeta gráfica. Las pruebas se ejecutan de una en una para que las que miden tiempo no compitan entre sí. Cada simulación sigue pudiendo usar varios hilos.

Para repetir los controles en Linux, tras la [instalación](uso.md#instalación) y con Python 3.12 o posterior, NumPy 2 y PyTorch disponibles, ejecuta estos comandos desde la raíz del proyecto.

```bash
cargo fmt --all -- --check
cargo clippy --release --workspace --all-targets --locked -- -D warnings
cargo build --release --workspace --locked
WGPU_BACKEND=vulkan cargo test --release --workspace --locked -- --test-threads=1
RUSTDOCFLAGS="-D warnings" cargo doc --release --workspace --no-deps --locked
```

Para usar el mismo controlador en Ubuntu, selecciona Lavapipe con `export VK_DRIVER_FILES="$(dpkg -L mesa-vulkan-drivers | grep '/icd.d/lvp.*\.json$')"` antes de las pruebas.

## Organización del código

| Crate | Responsabilidad | Archivos principales |
|---|---|---|
| `sim-core` | Contratos y reglas: mundos, tiempo, capas, controles, canales, medidores, estados. No conoce MuJoCo ni el panel | `simulation.rs`, `layer.rs`, `control.rs`, `channel.rs`, `meter.rs`, `rigid.rs`, `snapshot.rs` |
| `sim-rigid` | Capa base con MuJoCo, detrás del contrato `RigidBackend` | `lib.rs`, `mesh.rs`, `scene.rs`, `csrc/bridge.c`, `csrc/scene.c` |
| `sim-air` | Capa de viento | `lib.rs`, `weather.rs` |
| `sim-water` | Capa de agua | `lib.rs`, `immersion.rs` |
| `sim-soil` | Capa de arena | `lib.rs`, `law.rs`, `plates.rs` |
| `sim-compute` | [Kernels para la CPU y la GPU](investigacion/02-cpu-gpu.md#resultado-de-la-prueba-p2). El único que conoce CubeCL. Todavía no lo usa ninguna capa | `target.rs`, `heat.rs`, `scatter.rs`, `by_hand.rs` |
| `sim-brain` | Conexión con un cerebro externo, archivo de nervios, vista y grabaciones | `brain.rs`, `link.rs`, `nerves.rs`, `eye.rs`, `recording.rs` |
| `sim-tasks` | Medidores de tareas: llegar, mantenerse erguido, mirar y sostener | `lib.rs` |
| `sim-lab` | Lee experimentos, arma simulaciones, las ejecuta en su hilo y administra módulos, estados y el límite de CPU | `experiment.rs`, `modules.rs`, `library.rs`, `session.rs`, `live.rs`, `states.rs`, `machine.rs` |
| `sim-env` | Episodios para entrenar: recompensas, reinicio por mundo, y masa y fricción distintas en cada uno | `lib.rs` |
| `sim-panel` | Ventana, controles y visor 3D. Ejecutable `simulador` | `app.rs`, `form.rs`, `modules.rs`, `viewport.rs`, `render.rs`, `theme.rs` |
| `sim-cli` | Ejecución sin visor. Ejecutable `simulador-cli` | `main.rs` |
| `sim-py` | El simulador [desde Python](investigacion/03-aprendizaje.md#usar-el-módulo). Solo en Linux | `lib.rs`, `batch.rs`, `environment.rs` |

Cada crate depende solo de los anteriores en la tabla. `sim-lab` es el único que sabe qué motor y qué capas existen.

| Carpeta | Contenido | ¿En Git? |
|---|---|:---:|
| `experimentos`, `modelos` | Lo que se simula | Sí |
| `nervios` | Traducción entre un cuerpo y un cerebro | Sí |
| `ejemplos` | Dos cerebros en Python: uno mínimo y otro que resuelve una tarea | Sí |
| `entrenamiento` | Entrenador en Python, tareas y redes ya entrenadas | Sí |
| `docs` | Documentación | Sí |
| `cuerpo-humano` | Módulo con una persona y sus escenas, para enseñar a un cerebro | Sí |
| `scripts` | Instalación de MuJoCo | Sí |
| `vendor` | MuJoCo descargado | No |
| `estados` | Estados guardados | No |
| `runs` | Redes y curvas de cada entrenamiento | No |
| `target` | Archivos de compilación | No |

## Qué pasa en cada tick

`Simulation::run` repite este ciclo:

1. **Control.** Si toca, lee los canales que pidió y calcula las órdenes de los motores. Un control que depende de otro programa puede hacer esperar: `run` devuelve los ticks que alcanzó a dar, y la sesión sigue atendiendo órdenes.
2. **Capas.** Pone las fuerzas en cero y llama a cada capa, que suma la suya mirando el estado del tick anterior.
3. **Base.** Entrega las fuerzas al motor, que integra cuerpos y contactos.
4. Suma uno al contador de ticks.

Si no hay capas, los pasos 2 y 3 se reducen a pedirle al motor varios ticks de una vez. Por eso una capa apagada no cuesta nada, y encender la primera sí: obliga a leer y escribir los datos de cada cuerpo en cada tick.

Por encima, cada `Session` corre en un hilo propio y decide **cuándo** avanzar, según la velocidad pedida. Recibe órdenes por un canal y publica copias de su estado unas 60 veces por segundo. El panel solo lee esas copias.

## Reglas que no se pueden romper

Las pruebas automáticas las vigilan:

1. **El `dt` es fijo.** Si el equipo no alcanza la velocidad pedida, la simulación se atrasa y lo informa. Nunca agranda el paso.
2. **El resultado depende solo del experimento.** No de la cantidad de hilos, la velocidad, las pausas, ni de que alguien esté mirando. La excepción es un cerebro externo, y por eso se graba lo que ordena.
3. **El azar sale de `sim_core::rng`,** a partir de la semilla, el mundo y el tick, o el número de intento. Nunca de un generador con estado ni del reloj.
4. **Las capas suman fuerzas, no las reemplazan,** y no se conocen entre sí.
5. **Mirar no modifica.** Lo que necesitan el visor y los canales se calcula sobre una copia.
6. **Un estado se carga entero o no se carga.** Si algo no coincide, la simulación queda como estaba. Por eso `restore` no puede cambiar nada cuando falla.

## Agregar una capa

Esto vale para una capa que se integra en el simulador. Los [módulos](modulos.md) permiten añadir cuerpos y experimentos sin tocar este código. Para las capas están diseñados, y sin construir.

`sim-air` es el ejemplo completo y más corto. La documentación de `Layer` incluye otro mínimo, que se compila y ejecuta con las pruebas.

1. **Crear el crate** en `crates/sim-<nombre>`, copiando el `Cargo.toml` de `sim-air`, y agregarlo a `[workspace.dependencies]` en el `Cargo.toml` de la raíz.
2. **Implementar `Layer`.** Alcanza con `step`. Si la capa recuerda algo entre ticks, también `reset`, `restart`, `save` y `restore`: `restart` olvida un solo mundo, y `save` tiene que incluir todo lo que influya en el futuro.
3. **Describirla** con una función que devuelva un `Kind`, como `sim_air::wind`: identificador, nombre, ayuda y parámetros, cada uno con su unidad, sus límites y su valor por defecto. De ahí salen la lectura del experimento, los mensajes de error y los controles del panel.
4. **Agregarla a `Catalog::builtin`,** en `sim-lab/src/catalog.rs`, y su crate a las dependencias de `sim-lab`. No hay que tocar nada más: ni el lector de experimentos ni el panel.
5. **Validarla** en `sim-lab/tests/fisica.rs` contra una solución analítica o datos publicados.
6. **Crear un experimento** que la use. Las pruebas de reproducibilidad y de estados recorren todos los de la carpeta, salvo los que mueve un cerebro, así que la cubren sin escribir nada más.
7. **Documentarla** en [Crear experimentos](experimentos.md) y marcar el avance en el [plan](plan.md).

Un **control** nuevo sigue el mismo camino con `Controller`. Los incluidos están en `sim-core/src/control.rs`, y `sim-brain` es el ejemplo de uno que siente el cuerpo.

Un **medidor** nuevo, también, con `Meter`: dice qué canales lee, qué entrega y cómo lo calcula. No puede recordar nada entre ticks, y por eso no ocupa lugar en los estados. El incluido está en `sim-core/src/meter.rs`.

Consejos aprendidos con el viento:

- **Acotar las fuerzas.** Un arrastre fuerte sobre un cuerpo liviano puede invertir su velocidad en un solo tick y hacer explotar la simulación. El viento limita cada fuerza para que, como mucho, iguale la velocidad del aire.
- **Preparar al crear, no en cada tick.** Las áreas y los topes se calculan una vez.
- **Repartir por mundos** con `rayon`. Cada hilo escribe solo en sus filas, y así el resultado no depende de cuántos sean.

## Agregar el backend de NVIDIA

Todavía no se empezó. Primero hay que cerrar [D4](decisiones.md#d4-backend-nvidia-de-la-capa-base). Lo que ya está preparado:

- El contrato es `RigidBackend`, en `sim-core/src/rigid.rs`. El nuevo backend se elige en `Experiment::assemble`, el único lugar que nombra a MuJoCo.
- Los datos que cruzan el contrato son arreglos contiguos de todos los mundos.

Lo que habrá que resolver:

- **Las capas leen y escriben memoria de CPU.** Copiar esos datos en cada tick anularía la ventaja de la GPU, así que las capas necesitarán una versión que trabaje en ella.
- **Reproducibilidad.** No se puede exigir igualdad bit a bit con la CPU. Hacen falta pruebas de paridad con tolerancia.
- **Estados guardados.** Conviene que un estado de GPU se pueda abrir en CPU, para observar lo entrenado.

## Pruebas

| Archivo | Qué comprueba |
|---|---|
| `sim-core`, dentro del código | Descripción y validación de los parámetros, distribución del azar, ida y vuelta de los estados, detección de cualquier byte dañado, ejemplo de capa |
| `sim-rigid/tests/fuerzas.rs` | Cada mundo recibe su fuerza, las velocidades coinciden con el movimiento, errores claros |
| `sim-rigid/tests/canales.rs` | Lo que se siente coincide con el movimiento, la gravedad y el peso, y leerlo no cambia ni un bit. Reiniciar un mundo no toca los demás |
| `sim-rigid/tests/variar.rs` | Un mundo con otra masa o fricción se mueve y se siente bit a bit como un modelo con esos valores |
| `sim-brain`, dentro del código | Traducción de los nervios, dónde ve un ojo cada cosa y mensajes de error |
| `sim-tasks`, dentro del código | Que cada medidor distinga lo logrado de lo casi logrado, y los lados |
| `sim-lab/tests/cerebro.rs` | Con un cerebro de ensayo: un minuto repetido bit a bit, lentitud, cortes, estados a mitad de un turno, sesiones que no se traban. Que medir no cambia nada y llega al cerebro. Con Python instalado, los dos ejemplos: el brazo deja el cubo en su lugar, y repetir la grabación da lo mismo |
| `sim-lab/tests/fisica.rs` | Caída libre, plano inclinado, energía del péndulo, velocidad límite en el aire, estabilidad del arrastre, equilibrio del cuadrúpedo |
| `sim-water`, dentro del código | Volumen sumergido de cada forma, y cuánto frena el agua a lo que gira |
| `sim-soil`, dentro del código | Que las placas cubran toda la superficie, que la arena empuje sin tirar ni pasar de lo que da la ley, y que recuerde cada mundo por separado |
| `sim-compute/tests/kernels.rs` | Cada kernel contra la teoría y contra la misma cuenta escrita a mano, en la CPU, Vulkan y CUDA. Que los mundos no se mezclen y que los hilos no cambien ni un bit. Avisa de lo que falte en el equipo, y con `WGPU_BACKEND=vulkan` exige la GPU |
| `sim-lab/tests/suelo.rs` | Fuerza de la arena según el ángulo y la profundidad contra curvas publicadas. Que lo que cae se detenga donde se acaba su energía, sin rebotar ni ganar nada |
| `sim-lab/tests/agua.rs` | Flotación según Arquímedes, velocidad límite al hundirse, que nada gane energía ni se balancee sin parar, y arrastre de la corriente |
| `sim-lab/tests/viento.rs` | Espectro de la turbulencia contra la teoría, viento según la altura, forma de las ráfagas y continuación en medio de una |
| `sim-lab/tests/intentos.rs` | Cada mundo repite la tarea por su cuenta, y el resultado no depende de los hilos, de las pausas ni de los demás mundos |
| `sim-lab/tests/estados.rs` | Mismo resultado con cualquier cantidad de hilos, velocidad o visor; continuar un estado equivale a no parar |
| `sim-lab/tests/envivo.rs` | Lo que se mira desde otro programa es lo que hay, mostrarlo no cambia el resultado y quien mira no puede dar órdenes |
| `sim-lab/tests/catalogo.rs` | Mensajes de error de capas, medidores y controles, la misma capa dos veces, capas agregadas desde fuera y con memoria, configuración de los estados antiguos |
| `sim-lab/tests/combinar.rs` | Una criatura y un escenario de dos módulos en la misma escena, y su estado sin ninguno. Una pieza agregada se mueve igual que sola, y lo que nombra es siempre suyo |
| `sim-lab/tests/equipo.rs` | Límite de CPU. Solo en Linux |
| `sim-env/tests/masas.rs` | El viento, el agua y la arena tratan a cada mundo según lo que pesa en él |
| `sim-env/tests/igual.rs` | El entrenador mueve todos los experimentos igual que el simulador, también al volver a empezar |
| `sim-py/tests/python.rs` | Episodios que terminan por separado en 2048 mundos, y qué pasa si falla quien evalúa. Desde Python se llega al mismo resultado, bit a bit, y los datos no se copian. Solo en Linux, y con NumPy: si falta, avisa y no comprueba nada |
| `entrenamiento/pruebas.py` | La red incluida sostiene el péndulo. El entrenador lo aprende de cero, da siempre la misma red y no toma un corte por un fracaso. La ejecuta `python.rs`, y sin PyTorch prueba solo la red |
| `sim-panel`, dentro del código | Cámara, mallas, sombras y formato de números |
| `sim-panel/tests/panel.rs` | El panel de punta a punta, con clics simulados y sin abrir ventanas. Necesita Vulkan |

Las pruebas del panel pueden guardar una imagen de cada paso, útil para revisar cambios visuales y para renovar las de esta documentación:

```bash
mkdir -p /tmp/capturas && CAPTURAS=/tmp/capturas cargo test --release -p sim-panel
```

En Windows, las pruebas del panel y el ejemplo `foto` eligen por su cuenta el dibujante por software, que no llega a tiempo. Hay que pedirles Vulkan:

```bash
WGPU_BACKEND=vulkan cargo test --release --workspace
```

Dos pruebas miden tiempo real (`session_keeps_the_requested_pace` y las del panel). Con el equipo muy cargado pueden fallar sin que haya un error.

## Formato de los estados

Archivos `.simestado`, con los números en little-endian:

| Posición | Tamaño | Contenido |
|---:|---:|---|
| 0 | 8 | `SIMESTAD` |
| 8 | 4 | Versión del formato, hoy 1 |
| 12 | 4 | Largo del encabezado, *n* |
| 16 | *n* | Encabezado en JSON: tick, semilla, `dt`, datos del laboratorio, y nombre y tamaño de cada sección |
| 16 + *n* | | Las secciones, una tras otra |
| final | 4 | CRC-32 de todo lo anterior |

| Sección | Contenido |
|---|---|
| `modelo` | Modelo compilado, en el formato binario de MuJoCo |
| `base` | Estado de todos los mundos en f64, una fila por mundo |
| `capa.<nombre>` | Lo que devuelva `save` de cada capa. Vacía si no tiene estado |
| `control` | Lo mismo, del control. Falta si no recuerda nada. La de un cerebro es una línea JSON con el turno en curso, y las órdenes grabadas en f32 |

MuJoCo anota en `modelo` la ruta de cada malla, tal como se escribió. Por eso el mismo experimento abierto con otra ruta da una sección distinta, aunque simule igual. Si se abre con una ruta completa, quien reciba el estado puede leerla.

Los datos del laboratorio son el nombre, la configuración completa del experimento, la versión de MuJoCo y la fecha.

**Compatibilidad.** La configuración se guarda con los nombres de sus campos. Agregar uno opcional no rompe los estados anteriores. Renombrar o quitar uno, sí.

## Convenciones

- **Idioma.** Nombres del código en inglés. Textos para el usuario, claves de los archivos, comentarios y documentación en español.
- **Commits** en inglés, breves y en imperativo: `type(scope): subject`. Por ejemplo, `feat(air): add wind gusts`.
- **Comentarios** solo para lo que el código no puede decir: unidades, motivos y límites.
- **Errores** con `anyhow` y un mensaje que diga qué pasó y, si se puede, cómo resolverlo.
- **`unsafe`** solo en `sim-rigid`, en `sim-compute` y en `sim-lab/src/machine.rs`, siempre con un comentario `SAFETY`.
- **Unidades** del sistema internacional y ángulos en radianes. El eje z apunta hacia arriba. Los cuaterniones van en el orden `(w, x, y, z)`.

## Mantenimiento

### Actualizar MuJoCo

1. Cambiar `VERSION` y `SHA256` en `scripts/instalar-mujoco.sh` y ejecutarlo.
2. Pasar todas las pruebas. Los resultados pueden variar en los últimos decimales respecto de la versión anterior.
3. Avisar que **los estados guardados con la versión anterior dejan de abrirse**.

Para probar otra copia sin instalarla, se indica su carpeta en `MUJOCO_DIR` al compilar y se agrega su `lib` a `LD_LIBRARY_PATH` al ejecutar.

### Licencias

El proyecto usa [Apache 2.0](../LICENSE), la misma licencia que MuJoCo. Permite usarlo, modificarlo y redistribuirlo, e incluye una cesión expresa de patentes. Un modelo o una dependencia nuevos tienen que ser compatibles con ella. De terceros se usa:

| Componente | Licencia |
|---|---|
| MuJoCo, descargado en `vendor/` | Apache-2.0 |
| `modelos/humanoide.xml`, de los autores de MuJoCo | Apache-2.0, conservada en el archivo |
| Dependencias de Rust | Permisivas, casi todas MIT o Apache-2.0. Las fuentes del panel usan OFL y la licencia de Ubuntu |
| `colored`, solo para las pruebas del panel | MPL-2.0 |
