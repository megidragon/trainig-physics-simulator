# Módulos de terceros

**Pregunta:** ¿cómo ejecutar capas y herramientas escritas por otras personas sin riesgo, sin perder velocidad y sin romper la reproducibilidad?

**Conclusión:** código en **WebAssembly**, ejecutado con Wasmtime, y un contrato propio de memoria compartida. En las pruebas rindió igual que una capa nativa y permite guardar el estado de un módulo sin que su autor escriba nada.

## Opciones

| Opción | Velocidad | Aislado | Mismo archivo en todos los equipos | Observaciones |
|---|---|:---:|:---:|---|
| **WebAssembly** | Como la nativa, medido | **Sí** | **Sí** | Solo CPU |
| Librería nativa (`.so`) | Máxima | No | No | Puede hacer cualquier cosa en el equipo, y un error cierra el simulador |
| Crate de Rust compilado con el simulador | Máxima, y admite GPU | No | No | Obliga a compilar. Es el camino de las capas incluidas |
| Python en cada tick | Muy baja | No | Sí | Adecuado para entrenar y para herramientas, no para física |
| Lenguaje de scripts embebido | Baja | Sí | Sí | Otro lenguaje que aprender y mantener |

## Qué hacen otros

| Proyecto | Cómo se extiende | Qué se toma |
|---|---|---|
| [MuJoCo](https://mujoco.readthedocs.io/en/stable/programming/extension.html) | Librerías nativas. Cada una declara sus capacidades y atributos, y guarda su estado en un lugar visible | Declarar qué aporta cada pieza y validar sus parámetros al cargar |
| [Gazebo](https://gazebosim.org/api/sim/9/createsystemplugins.html) | Librerías nativas con momentos de llamada: antes, durante y después de la física | Separar lo que modifica de lo que solo observa |
| [Zed](https://zed.dev/blog/zed-decoded-extensions), un editor | WebAssembly con Wasmtime. [Descartó las librerías nativas](https://zed.dev/blog/language-extensions-part-1) porque no evitan que un fallo cierre el programa | El aislamiento y las versiones del contrato |
| [FMI](https://fmi-standard.org/docs/3.0), estándar de simulación | Un `.zip` con una descripción de variables y unidades, y el código | La descripción como única fuente para interfaz, unidades y validación |

FMI es lo más cercano, pero sus módulos llevan librerías nativas y simulan un solo sistema por copia. No encaja con miles de mundos ni con código de desconocidos.

## Mediciones

Prototipo con Wasmtime 48.0.12: la capa de viento, reescrita como módulo, frente a la incluida. 256 humanoides, 200 ticks, 8 hilos, mejor de 12 repeticiones, el 2026-12-23.

| Variante | Pasos/s | Tiempo frente a la nativa |
|---|---:|---:|
| Sin capas | 335 618 | |
| **Viento nativo** | 165 336 | |
| **Viento como módulo** | 170 044 | −2,8 % |
| Con SIMD de 128 bits | 166 420 | −0,7 % |
| Con límite de tiempo por épocas | 170 786 | −3,2 % |
| Con límite por instrucciones | 166 984 | −1,0 % |
| Normalizando los valores NaN | 147 890 | +11,8 % |
| Un módulo que no hace nada | 155 535 | +6,3 % |

Las diferencias de hasta un 6 % son ruido: el módulo vacío no puede tardar más que el de viento. Lo que cuesta es leer y escribir los datos de los cuerpos en cada tick, algo que también paga la capa nativa. Cambiar el tamaño de los grupos entre 8, 32 y 64 mundos no cambió nada apreciable.

| Comprobación | Resultado |
|---|---|
| Mismo resultado con 1 y con 8 hilos | Sí, bit a bit |
| Guardar, abrir y continuar equivale a no parar, copiando solo la memoria | Sí, bit a bit |
| Reiniciar equivale a empezar de nuevo | Sí, bit a bit |
| Igual a la capa nativa | Bit a bit con SIMD. Sin SIMD, no |
| Un error del módulo no cierra el simulador y muestra su motivo | Sí |
| Tamaño de un módulo | 26 a 34 KB |
| Tiempo de carga | 9 ms |
| Estado guardado | 136 KB para 70 mundos |
| Una sola variable global modificable, el puntero de pila | Sí, en los cuatro módulos |

**Costo para el proyecto.** El prototipo completo usa 130 dependencias de Rust, y la línea de comandos actual, 38. Por eso Wasmtime queda en un crate aparte.

**Sin probar:** la tabla de datos (el prototipo usó punteros fijos), los controles y medidores, las herramientas, los dibujos, y módulos escritos en C u otro lenguaje.

### Decisiones que salen de las mediciones

- **Límite de tiempo por épocas.** No es exacto, pero solo se usa para detener la simulación, nunca para cambiar un resultado.
- **Sin normalizar NaN.** Cuesta un 12 % y solo importa si aparecen valores inválidos, que ya detienen la simulación.
- **Grupos de 32 mundos.** El tamaño da igual para la velocidad, y con 32 hay menos copias de memoria.

## Por qué un contrato propio

WebAssembly tiene un sistema estándar de interfaces, el [modelo de componentes](https://github.com/WebAssembly/component-model), que es el que usa Zed. Aquí se descarta por dos motivos:

- **Oculta la memoria del módulo.** Sin acceso a ella, cada autor tendría que escribir cómo guardar y restaurar su estado, y un olvido rompería los estados guardados sin avisar.
- **Copia las listas en cada llamada,** reservando memoria nueva. Con un tick cada pocos milisegundos y miles de mundos, es trabajo que se puede evitar.

A cambio hay que mantener una descripción de la memoria y una ayuda para cada lenguaje. Es asumible porque son pocas funciones y solo intercambian números.

## Versión de Wasmtime

Conviene la **48**, que es de soporte largo: [una de cada doce lo es, durante 24 meses](https://docs.wasmtime.dev/stability-release.html). Pide Rust 1.95, el mismo mínimo que este proyecto. Las demás versiones se mantienen solo dos meses, y las correcciones de seguridad importan cuando se ejecuta código ajeno.

## Cerebros externos

El caso de referencia es [human-brain-little](https://github.com/megidragon/human-brain-little). Según [su documentación](https://github.com/megidragon/human-brain-little/blob/main/docs/INTERFAZ.md):

- Es un servidor TCP con mensajes JSON, y el mundo es el cliente.
- Recibe magnitudes físicas, no actividad de neuronas. Entrega la activación de 76 músculos, 40 de ellos del cuerpo, y el par de 20 articulaciones.
- Cada turno dura un múltiplo de 10 ms, 20 por omisión, y su acción se aplica en el turno siguiente.
- La red de 8 millones de neuronas tarda unos 14 s por segundo simulado en CPU y 1,9 s en una RTX 3060. La del 5 % va casi en tiempo real.

De ahí salen tres requisitos del diseño: el simulador espera al cerebro, los nombres y rangos se traducen con datos en lugar de código, y varios músculos del modelo pueden depender de uno solo del cerebro.

**Construido** en `sim-brain` y probado con un cerebro de ensayo que habla el mismo protocolo. **Sin probar:** la conexión entre los dos programas reales.

### Cuerpos con músculos

| Necesidad | Situación |
|---|---|
| Músculos con inserciones reales y tendones que rodean huesos | MuJoCo los incluye |
| Modelo humano completo | [MyoFullBody](https://github.com/MyoHub/myo_sim): 123 articulaciones y 416 músculos, Apache 2.0. No se probó en este simulador |
| Sensores de tacto, giro, aceleración, y largo y fuerza de tendones | Se leen por nombre, como [canales](../cerebros.md#canales) |
| Estado de los músculos en los guardados | Ya incluido: se guarda el estado de integración completo |
| Verlos en el panel | Falta: el visor no dibuja mallas ni tendones |

## Unir modelos

MJCF tiene un elemento `<attach>` que inserta un modelo en otro y antepone un prefijo a sus nombres. Se probó con el cuadrúpedo, el humanoide completo y una rampa en una sola escena, con 4 mundos y órdenes al azar. Funcionó sin cambios en el motor.
