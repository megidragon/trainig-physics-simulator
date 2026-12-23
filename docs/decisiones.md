# Decisiones técnicas

Cada decisión indica su estado y **qué la haría cambiar**. Las marcadas como *propuesta* dependen de una prueba de la [fase 0](plan.md#fase-0-pruebas-de-viabilidad).

| # | Decisión | Estado |
|---|---|---|
| [D1](#d1-rust-como-lenguaje-del-motor) | Rust como lenguaje del motor | Aceptada |
| [D2](#d2-no-escribir-un-solver-de-cuerpos-rígidos) | No escribir un solver de cuerpos rígidos | Aceptada |
| [D3](#d3-mujoco-para-la-capa-base-en-cpu) | MuJoCo para la capa base en CPU | Aceptada |
| [D4](#d4-backend-nvidia-de-la-capa-base) | Backend NVIDIA: MuJoCo Warp como favorito | Abierta (P3) |
| [D5](#d5-cubecl-para-los-kernels-propios) | CubeCL para los kernels propios | Confirmada en parte por P2. Falta P3 |
| [D6](#d6-niveles-de-fidelidad-por-capa) | Niveles de fidelidad por capa | Aceptada |
| [D7](#d7-entrenamiento-en-python-motor-en-rust) | Entrenamiento en Python, motor en Rust | Aceptada |
| [D8](#d8-panel-nativo-con-egui-y-visor-propio) | Panel nativo con egui y visor propio | Aceptada |
| [D9](#d9-mpm-como-único-método-de-partículas) | MPM como único método de partículas | Propuesta |
| [D10](#d10-módulos-de-terceros-en-webassembly) | Módulos de terceros en WebAssembly | Aceptada. Construidos los que no llevan código |
| [D11](#d11-los-módulos-describen-su-interfaz) | Los módulos describen su interfaz, no la programan | Aceptada, construida en parte |
| [D12](#d12-cerebros-externos-por-conexión) | Cerebros externos por conexión, con el simulador como cliente | Aceptada y construida |
| [D13](#d13-el-éxito-es-una-medida-no-un-premio) | El éxito es una medida, no un premio | Aceptada y construida |
| [D14](#d14-cada-mundo-repite-la-tarea-por-su-cuenta) | Cada mundo repite la tarea por su cuenta | Aceptada y construida |

## D1. Rust como lenguaje del motor

**Decisión.** El núcleo, las capas propias y el visor se escriben en Rust.

**Alternativa seria: Newton (Python y Warp).** Ya ofrece cuerpos rígidos, MPM y acoplamiento entre solvers en NVIDIA. Partir de ahí daría suelo granular en GPU bastante antes.

**Por qué Rust igualmente:**

- Lo que más valor aporta aquí son las capas baratas: vóxeles excavables, flotación local, calor, reacciones. Ninguna figura entre los solvers de Newton, así que habría que escribirlas de todos modos.
- La CPU es un requisito de primer nivel, y con pocos mundos es la opción más rápida.
- El equipo de desarrollo no tiene NVIDIA. Con Rust se puede probar el código de GPU aquí mismo vía Vulkan; con Warp, no.
- Hay experiencia previa favorable con el lenguaje.

**Costo asumido.** El backend NVIDIA de la capa base no tiene hoy una opción madura en Rust. Es la mayor debilidad de esta decisión.

**Cambiaría si** P3 falla con ambos candidatos. En ese caso conviene reconsiderar Newton como base y escribir las capas en Warp.

## D2. No escribir un solver de cuerpos rígidos

**Decisión.** Reutilizar uno existente.

**Por qué.** Contactos y articulaciones estables llevan años de trabajo, y las redes explotan cualquier defecto. El esfuerzo rinde más en las capas.

**Cambiaría si** el solver elegido no permitiera aplicar las fuerzas de las capas mundo por mundo.

## D3. MuJoCo para la capa base en CPU

**Decisión.** MuJoCo 4.2.0, la librería oficial, con un puente propio en C de unas 150 líneas.

**Por qué.** Es el más rápido en CPU de los comparados en robots articulados (entre 2 y 4 veces sobre Rapier con miles de mundos), su API por lotes es reproducible bit a bit, y ya incluye los niveles más simples de agua y viento. [Detalle](investigacion/01-motores-rigidos.md#por-qué-mujoco-en-cpu).

**Confirmada por P1.** Acepta fuerzas distintas en cada mundo, da el mismo resultado con cualquier cantidad de hilos y supera el rendimiento pedido. [Mediciones](investigacion/01-motores-rigidos.md#resultado-de-la-prueba-p1).

**Por qué no `mujoco-rs`.** Era la primera opción, pero su licencia incluye una reserva sobre usar el software para entrenar modelos de aprendizaje automático. Otro punto permite el uso normal como dependencia, así que quizá no nos afecte, pero un motor hecho para entrenar redes no debería apoyarse en una ambigüedad. MuJoCo en sí es Apache-2.0, sin esa reserva. El puente propio además permite usar la versión 4.2.0, cuando `mujoco-rs` va por la 3.17.0.

**Alternativa.** Rapier: Rust puro y con cuerpos que se agregan en caliente. Queda como plan B.

**Costo asumido.** Dependencia de una librería en C, un puente que mantener y escenas con cantidad de cuerpos casi fija.

**Cambiaría si** una capa necesitara agregar y quitar cuerpos de forma continua.

## D4. Backend NVIDIA de la capa base

**Estado: abierta.** La cierra la prueba [P3](plan.md#p3-capa-base-en-nvidia), y ya hay un equipo con NVIDIA donde hacerla. Mientras tanto se desarrolla solo para CPU, detrás del contrato `RigidBackend`.

**Favorito:** MuJoCo Warp, porque comparte modelo y formulación con el modo CPU.
**Alternativa:** Nexus, que se integra directamente en Rust y permite agregar cuerpos, pero usa otro solver y es experimental.

**Criterio, en orden:**

1. Que las capas puedan leer y escribir fuerzas en su memoria sin pasar por la CPU.
2. Que una política entrenada en NVIDIA funcione en el modo CPU.
3. Pasos por segundo con 4096 mundos.

## D5. CubeCL para los kernels propios

**Decisión.** Escribir los kernels una vez en CubeCL y generar CUDA, Vulkan y CPU.

**Por qué.** Es la única opción evaluada que cubre los tres destinos con Rust estable. [Comparación](investigacion/02-cpu-gpu.md#opciones-para-escribir-kernels).

**Confirmada en parte por P2.** Los mismos kernels dan lo mismo en CUDA, Vulkan y CPU, y en la CPU rinden al menos lo que la versión escrita a mano. [Mediciones](investigacion/02-cpu-gpu.md#resultado-de-la-prueba-p2). Falta saber si puede usar memoria CUDA ajena, que es parte de [P3](plan.md#p3-capa-base-en-nvidia).

**Costo asumido.** Está en fase alfa y su API cambia. Se fija la versión y se la confina a `sim-compute`. En Windows con las herramientas de GNU, las que usa este proyecto, solo funciona Vulkan: una capa que use CubeCL necesitará allí la versión a mano, o cambiar de herramientas.

**Cambiaría si:**

- No puede usar memoria CUDA ajena. Alternativa: kernels CUDA lanzados directamente en NVIDIA.
- Su versión de CPU rinde menos de la mitad que una escrita a mano. Alternativa: rayon para CPU y CubeCL solo para GPU.

## D6. Niveles de fidelidad por capa

**Decisión.** Cada capa ofrece varios modelos, del más barato al más completo, con la misma interfaz.

**Por qué.** Entre el modelo de fuerzas y el fluido completo hay unas 50 veces de diferencia de costo por pez. Un único nivel obligaría a elegir entre velocidad y realismo para todos los casos.

**Regla.** Se implementa primero el nivel más barato que permita aprender la tarea. Un nivel superior se construye cuando una criatura concreta lo necesita.

## D7. Entrenamiento en Python, motor en Rust

**Decisión.** Exponer el motor con PyO3 y entrenar con PyTorch.

**Por qué.** Los algoritmos y herramientas maduros están ahí. [Detalle](investigacion/03-aprendizaje.md#por-qué-no-entrenar-en-rust).

**Cambiaría si** Burn incorpora PPO y SAC probados. La interfaz de `sim-env` es de Rust, así que el cambio no afectaría al motor.

## D8. Panel nativo con egui y visor propio

**Decisión.** Una aplicación de escritorio en Rust: controles con egui, y la escena 3D dibujada con wgpu dentro de la misma ventana.

**Reemplaza** al plan anterior de dos etapas (visor de `mujoco-rs` y después Bevy). El primero cayó junto con esa librería, y el panel pasó a ser un requisito.

**Por qué egui y wgpu:**

- Los controles y la escena comparten ventana, proceso y tarjeta gráfica. No hay que copiar imágenes ni coordinar dos programas.
- Lo que hay que dibujar es poco: seis formas, mallas de un solo color, sombras y una cuadrícula. Un motor de juegos trae mucho más de lo necesario y tarda más en compilar.
- El panel se prueba de punta a punta sin abrir ventanas, con clics y capturas reales.

**Alternativa.** Panel web. Permitiría controlar un equipo remoto, algo útil cuando la GPU esté en otro ordenador, pero agrega un servidor y el envío de cada cuadro por red.

**Costo asumido.** Agua, túneles y temperatura habrá que dibujarlos a mano.

**Cambiaría si** hiciera falta controlar simulaciones a distancia. `sim-lab` no depende del panel, así que se podría sumar una interfaz web sin tocar el motor.

## D9. MPM como único método de partículas

**Decisión.** Usar MLS-MPM para agua, arena y barro en los niveles altos.

**Por qué.** Una sola implementación cubre tres materiales y sus mezclas, y rinde mejor que SPH en la única comparación encontrada sobre GPU integrada.

**Cambiaría si** el agua resulta demasiado viscosa o inestable. Alternativa: FLIP solo para agua.

## D10. Módulos de terceros en WebAssembly

**Decisión.** El código de los módulos se ejecuta aislado con Wasmtime, con un contrato propio de memoria compartida. Lo que no necesita código, como cuerpos y experimentos, son solo archivos.

**Por qué:**

- Un módulo no puede tocar los archivos ni la red del equipo. Tampoco al abrir un estado guardado por otra persona.
- El mismo archivo sirve en cualquier equipo, sin compilar.
- Rinde como una capa nativa. [Mediciones](investigacion/08-modulos.md#mediciones).
- Su memoria es su estado completo, así que guardar y continuar funciona sin que el autor haga nada.

**Alternativas.** Librerías nativas, descartadas por seguridad y porque hay que compilarlas para cada sistema. El modelo de componentes de WebAssembly, descartado porque [oculta la memoria](investigacion/08-modulos.md#por-qué-un-contrato-propio).

**Costo asumido.** Más dependencias, confinadas a `sim-wasm`, un contrato que mantener y ninguna ejecución en GPU.

**Cambiaría si** los módulos más usados necesitaran GPU. Se estudiaría admitir kernels en un formato portable, después de cerrar [D4](#d4-backend-nvidia-de-la-capa-base).

## D11. Los módulos describen su interfaz

**Decisión.** Un módulo declara parámetros, medidas y dibujos. El panel los muestra con sus propios controles.

**Por qué.** Todos se manejan igual, funcionan sin visor, y el panel puede cambiar por dentro sin romperlos. Además, la misma descripción valida los valores y documenta el módulo.

**Costo asumido.** Una herramienta con una interfaz muy particular tiene que ser un programa aparte.

**Cambiaría si** varias herramientas útiles no pudieran expresarse así.

## D12. Cerebros externos por conexión

**Decisión.** El simulador se conecta por TCP a un cerebro que actúa como servidor, con el protocolo de [human-brain-little](https://github.com/megidragon/human-brain-little). Un archivo de nervios traduce nombres y rangos.

**Por qué:**

- El cerebro puede estar en cualquier lenguaje, usar su propia GPU y seguir vivo entre simulaciones.
- El protocolo ya existe y está en uso. Inventar otro obligaría a escribir un traductor.
- Traducir con datos permite cambiar de cuerpo sin tocar el cerebro, y al revés.

**Alternativa.** Cargar el cerebro dentro del simulador, por ejemplo como módulo. Sirve para redes pequeñas ya entrenadas, no para millones de neuronas que siguen aprendiendo.

**Costo asumido.** Un turno de retraso entre sentir y actuar, y resultados que solo se pueden repetir desde una grabación.

**No reemplaza a [D7](#d7-entrenamiento-en-python-motor-en-rust).** Para entrenar con miles de mundos, Python usa el motor directamente y sin mensajes.

**Cambiaría si** el texto en JSON fuera el cuello de botella, por ejemplo al enviar imágenes. Alternativa: el mismo protocolo con memoria compartida.

## D13. El éxito es una medida, no un premio

**Decisión.** Un experimento puede declarar **medidores**, que calculan si una tarea se logró y cuánto falta. No premian a nadie: publican canales, y cada quien decide qué hacer con ellos.

**Por qué:**

- Un cerebro como human-brain-little no recibe premios. El archivo de nervios convierte la medida en un sabor, y otro cerebro puede usarla de otra forma.
- La misma medida sirve para el panel, la ejecución sin visor y, en la fase 2, como recompensa al entrenar en Python.
- Cambiar el premio no obliga a cambiar la escena.

**Regla.** Una medida depende solo del instante actual. Así no hay nada que guardar en los estados, y medir más o menos veces no cambia el resultado.

**Costo asumido.** No se puede medir lo que exige memoria, como el tiempo que tardó o si alguna vez se logró. Eso queda para quien lee la medida.

**Cambiaría si** varias tareas necesitaran memoria. Entonces los medidores guardarían su estado, como las capas.

## D14. Cada mundo repite la tarea por su cuenta

**Decisión.** El núcleo decide cuándo termina un intento y reinicia solo ese mundo. El tiempo no vuelve atrás, y quien aprende no se entera más que por un aviso.

**Por qué:**

- Un cerebro no puede volver a cero con cada fracaso: perdería lo aprendido. Tampoco puede haber una persona pulsando **Reiniciar** miles de veces.
- Al entrenar con miles de mundos, cada uno termina en un momento distinto. Es el mismo reinicio, así que se construye una sola vez.
- Como el azar de cada intento sale de la semilla, el mundo y su número, una sesión de cien intentos se repite entera, bit a bit.

**Regla.** Los intentos se revisan en el mismo instante en que decide el control. Así ninguno recibe una orden pensada para el anterior.

**Costo asumido.** Un éxito que dure menos que el intervalo entre dos decisiones puede pasar inadvertido.

**Cambiaría si** hiciera falta empezar desde lugares que no salgan de la postura inicial, por ejemplo desde un estado guardado a mitad de la tarea.
