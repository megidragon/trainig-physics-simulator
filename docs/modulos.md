# Módulos

Cómo se podrán añadir al simulador cuerpos, capas, controles y herramientas hechos por otras personas, y cómo conectarle un cerebro que vive en otro programa.

> **Diseñado, y en construcción.** Ya funciona la base: elegir capas y controles en el panel a partir de su descripción, y usar la misma capa varias veces. Importar módulos y conectar cerebros todavía no. El orden de trabajo está en el [plan](plan.md#módulos-y-conexiones).

- [Qué se puede añadir](#qué-se-puede-añadir)
- [Un módulo por dentro](#un-módulo-por-dentro)
- [Usarlo en un experimento](#usarlo-en-un-experimento)
- [Importar un módulo](#importar-un-módulo)
- [Canales: el idioma común](#canales-el-idioma-común)
- [Conectar un cerebro externo](#conectar-un-cerebro-externo)
- [Interfaz en el panel](#interfaz-en-el-panel)
- [Seguridad](#seguridad)
- [Resultados repetibles y estados guardados](#resultados-repetibles-y-estados-guardados)
- [Límites](#límites)

Los detalles para programar uno están en [Contratos de los módulos](modulos-contratos.md).

## Qué se puede añadir

| Pieza | Qué aporta | ¿Lleva código? | Ejemplo |
|---|---|:---:|---|
| **Modelo** | Una criatura, un objeto o un escenario | No | Un cuerpo humano con músculos, un terreno con dunas |
| **Experimento** | Una prueba lista para iniciar | No | «Cruzar las dunas con viento» |
| **Nervios** | Qué siente y qué mueve un cerebro en un cuerpo concreto | No | El codo del modelo con el codo del cerebro |
| **Capa** | Un fenómeno físico que actúa sobre los cuerpos | Sí | Corrientes térmicas, imanes |
| **Control** | Quién mueve los motores | Sí | Un reflejo, un generador de marcha |
| **Medidor** | Mediciones nuevas, sin tocar la física | Sí | Longitud de zancada, esfuerzo por metro |
| **Herramienta** | Convierte o genera archivos, fuera de la simulación | Sí | Importar otro formato, generar un gusano de *n* segmentos, exportar trayectorias |

Un **módulo** es una carpeta con una o varias de estas piezas. Todas son opcionales: un módulo puede ser solo un cuerpo, y una simulación paga solo por las piezas que usa.

Lo que más se comparte, cuerpos y experimentos, no necesita programar. Las piezas con código se escriben una vez y funcionan en cualquier equipo, sin volver a compilarlas.

## Un módulo por dentro

```text
termicas/
├── modulo.toml          qué es y qué aporta: el único archivo obligatorio
├── termicas.wasm        código, si lo hay
├── modelos/planeador.xml
├── experimentos/planeo.toml
├── README.md
└── LICENSE
```

`modulo.toml` describe el módulo y cada una de sus piezas:

```toml
formato = 1

[modulo]
id = "megidragon/termicas"
nombre = "Corrientes térmicas"
version = "1.0.0"
descripcion = "Columnas de aire que suben, para aprender a planear."
licencia = "Apache-2.0"

[[modelo]]
id = "planeador"
nombre = "Planeador"
clase = "criatura"
archivo = "modelos/planeador.xml"

[[capa]]
id = "columna"
nombre = "Columna de aire"
codigo = "termicas.wasm"
contrato = 1
lee = ["cuerpos"]

[[capa.parametro]]
id = "centro"
nombre = "Centro"
tipo = "numero"
unidad = "m"
defecto = [0.0, 0.0]

[[capa.parametro]]
id = "radio"
nombre = "Radio"
tipo = "numero"
unidad = "m"
defecto = 3.0
minimo = 0.1

[[capa.parametro]]
id = "velocidad"
nombre = "Velocidad en el centro"
tipo = "numero"
unidad = "m/s"
defecto = 4.0

[[capa.parametro]]
id = "arrastre"
nombre = "Arrastre"
tipo = "numero"
unidad = "kg/m"
defecto = 0.5
minimo = 0.0

[[capa.medida]]
id = "cuerpos-dentro"
nombre = "Cuerpos dentro de la columna"
```

De esa descripción sale todo lo que el usuario ve: los controles del panel, los límites de cada valor, los gráficos y los mensajes de error. Quien escribe el módulo no programa ninguna interfaz.

## Usarlo en un experimento

Las piezas se nombran como `autor/modulo:pieza`. Si el módulo tiene una sola de ese tipo, alcanza con `autor/modulo`.

```toml
nombre = "Planear en una térmica"
modelo = "megidragon/termicas:planeador"

[requiere]
"megidragon/termicas" = "1.0"

[capas.viento]                       # incluida en el simulador
velocidad = [2.0, 0.0, 0.0]

[capas.columna]                      # de un módulo
usa = "megidragon/termicas:columna"
radio = 5.0
velocidad = 6.0
```

- Los experimentos actuales siguen valiendo sin cambios. `[capas.viento]` no lleva `usa` porque está incluida.
- El nombre después de `capas.` lo elige quien escribe el experimento. Se puede usar la misma capa varias veces, por ejemplo dos columnas en lugares distintos.
- `[requiere]` indica la versión mínima compatible. Si falta el módulo, el panel dice cuál es, en lugar de fallar sin explicación.
- El orden de las capas en el archivo no influye en el resultado: se calculan por orden alfabético.

### Combinar modelos

Una criatura de un módulo, el terreno de otro y objetos propios se unen en la misma escena:

```toml
modelo = "ana/animales:gato"

[[agrega]]
modelo = "luis/terrenos:dunas"

[[agrega]]
modelo = "../modelos/caja.xml"
posicion = [2.0, 0.0, 0.5]
nombre = "caja"
```

La criatura principal es siempre `modelo`: es la que se mide y se sigue con la cámara. Los nombres internos de cada pieza agregada llevan delante su `nombre`, como `caja/tapa`, para que no choquen entre sí.

MuJoCo ya sabe unir modelos. Se comprobó con el cuadrúpedo, el humanoide y una rampa en una sola escena, sin modificar el motor.

## Importar un módulo

| Desde | En el panel | Sin visor |
|---|---|---|
| Un `.zip` o una carpeta | **Módulos → Importar…** | `simulador-cli modulo instalar termicas.zip` |
| Una dirección de GitHub | **Módulos → Importar…** y pegar la dirección | `simulador-cli modulo instalar https://github.com/…` |
| A mano | Copiar la carpeta en `modulos/autor/modulo` y pulsar **Recargar** | Lo mismo |

El `.zip` puede tener `modulo.toml` en la raíz o dentro de una única carpeta. Es la forma de los que genera GitHub, así que **cualquier repositorio con un `modulo.toml` se puede importar tal cual**.

Antes de instalar se muestra el nombre, la autoría, la licencia, qué piezas trae y si contiene código. Nada se descarga ni se actualiza sin que alguien lo pida.

Para quien los crea:

| Comando | Qué hace |
|---|---|
| `simulador-cli modulo nuevo mi-capa` | Crea la carpeta con un ejemplo que ya funciona |
| `simulador-cli modulo comprobar` | Revisa la descripción, carga cada pieza y busca resultados no repetibles |
| `simulador-cli modulo empaquetar` | Genera el `.zip` |

No hay un catálogo central. Para empezar alcanza con compartir direcciones. Si hiciera falta, una lista en un repositorio público no cambiaría nada de lo anterior.

## Canales: el idioma común

Cada cosa que se puede leer o mover tiene un nombre estable, una unidad y un tamaño. Es el **canal**.

| Canal | Qué es | Unidad |
|---|---|---|
| `articulacion/rodilla/angulo` y `…/velocidad` | Estado de una articulación | rad y rad/s, o m y m/s |
| `cuerpo/cabeza/posicion`, `…/rotacion`, `…/velocidad`, `…/giro` | Movimiento de un cuerpo | m, cuaternión, m/s, rad/s |
| `sensor/palma` | Un sensor definido en el modelo: tacto, aceleración, fuerza | La del sensor |
| `musculo/soleo/largo`, `…/velocidad`, `…/fuerza` | Lo que sienten el huso muscular y el tendón | m, m/s, N |
| `motor/soleo` | Orden a un motor o músculo. El único que se escribe | La del motor |
| `medida/columna/cuerpos-dentro` | Lo que calcula una capa o un medidor | La declarada |

Los usan todos por igual: módulos, cerebros externos, gráficos, exportaciones y, más adelante, el entrenamiento en Python. Por eso conectar una herramienta nueva es elegir canales, no escribir un adaptador para cada caso.

Solo se calculan y copian los canales que alguien pidió.

## Conectar un cerebro externo

Un cerebro puede ser otro programa, en cualquier lenguaje y con su propio ritmo de cálculo. El caso de referencia es [human-brain-little](https://github.com/megidragon/human-brain-little), una red de neuronas de impulsos con receptores y músculos anatómicos. Ya funciona como servidor y espera que un mundo se conecte, así que **el simulador se conecta a él como un mundo más**, con el mismo protocolo.

```toml
nombre = "Primeros movimientos"
modelo = "megidragon/cuerpo-humano:adulto"

[control]
tipo = "cerebro"
direccion = "127.0.0.1:8765"
nervios = "megidragon/cuerpo-humano:nervios"
cada_ms = 20
grabar = true
```

### Los nervios

El cerebro habla de `codo_D` y de magnitudes normalizadas. El modelo, de `elbow_right` y de radianes. Un archivo de **nervios** une los dos, sin programar:

```toml
formato = 1

# Lo que el cerebro siente: campo del mensaje = canal del simulador
[siente]
"cabeza.giro" = "sensor/giroscopo_cabeza"
"cabeza.aceleracion" = "sensor/acelerometro_cabeza"
"articulaciones.codo_D.angulo" = { de = "articulacion/elbow_right/angulo", rango = [0.0, 2.6], a = [-1, 1] }
"articulaciones.codo_D.carga" = { de = ["musculo/BIClong/fuerza", "musculo/BICshort/fuerza"], rango = [0, 600], a = [0, 1] }

# Lo que el cerebro mueve: canal del simulador = campo del mensaje
[mueve]
"motor/BIClong" = "musculos.biceps_D"
"motor/BICshort" = "musculos.biceps_D"
"motor/elbow_right" = { de = "articulaciones.codo_D.par", escala = 40 }
```

- **Un músculo del cerebro puede mover varios del modelo**, y varios sensores se pueden promediar en un solo nervio. Hace falta: la red tiene 40 músculos en el cuerpo, y un modelo anatómico completo, varios cientos.
- **Sirve para los dos tipos de cuerpo.** Con motores en las articulaciones se usa `par`. Con músculos se usa la activación de cada uno.
- **Las posiciones reales van en el modelo**, no aquí. MJCF ya permite definir músculos con sus puntos de inserción y tendones que rodean huesos, y colocar cada receptor en su lugar.
- **Se comprueba al abrir.** Si un canal no existe, el mensaje dice cuál es y propone los parecidos.

Como cuerpo de partida existe [MyoFullBody](https://github.com/MyoHub/myo_sim), un modelo anatómico para MuJoCo con 123 articulaciones y 416 músculos, con licencia Apache 2.0.

### El ritmo

El simulador y el cerebro avanzan **por turnos de la misma duración**, `cada_ms`:

1. El simulador envía lo que siente el cuerpo en el instante *t*.
2. El cerebro vive 20 ms y, **a la vez**, el cuerpo se mueve 20 ms con la orden anterior.
3. Llega la orden nueva y se aplica en el turno siguiente.

Ese turno de retraso hace de tiempo de conducción del nervio, y permite que los dos programas calculen al mismo tiempo.

**Si el cerebro tarda más que el tiempo real, el cuerpo espera.** Una red grande puede necesitar varios segundos por cada segundo simulado, y el resultado es el mismo que con un equipo más rápido. La regla de siempre: la velocidad no cambia la física.

### Grabar y repetir

Con `grabar = true` se guardan las órdenes que llegaron. Después se puede repetir la sesión **sin el cerebro**, a cualquier velocidad, para mirarla o medirla. En CPU, la repetición es idéntica.

### Qué falta decidir con el cerebro

| Asunto | Situación |
|---|---|
| Volver a un estado anterior | El cerebro sabe guardar por pedido, pero no cargar. Hasta que tenga ese mensaje, volver atrás dejaría el cuerpo y el cerebro en momentos distintos, así que se desactiva con una explicación |
| La vista | Necesita dibujar lo que ve cada ojo sin abrir una ventana. Se agrega después: los demás sentidos no dependen de ella |
| Tacto en toda la piel | El modelo tiene que definir las zonas sensibles. Con las manos, los pies y la espalda alcanza para empezar |
| Varios mundos | Un cerebro por mundo. Se empieza con uno |

## Interfaz en el panel

Un módulo **describe** lo que necesita y el panel lo dibuja con sus propios controles:

| Lo que declara | Lo que aparece |
|---|---|
| Un parámetro numérico | Un campo con su unidad y sus límites |
| Un parámetro con opciones, o de sí o no | Una lista, o una casilla |
| Una medida | Un gráfico, y una columna al exportar |
| Un dibujo: flechas, puntos, líneas o una superficie | Se ve en la escena 3D, con una casilla para ocultarlo |

Así todos los módulos se manejan igual, funcionan también sin visor y siguen sirviendo si el panel cambia.

**Elegir qué se simula.** Las capas de los módulos instalados aparecerán en la sección «Capas» junto a las incluidas, cada una con su casilla y sus valores, y sus controles en la lista «Control». Es el mecanismo que ya usan el viento y los controles incluidos. No hace falta que el experimento los mencione.

Un módulo no puede dibujar ventanas propias. Si una herramienta necesita una interfaz especial, conviene que sea un programa aparte que use los archivos exportados o la conexión de cerebros.

## Seguridad

Un módulo lo puede escribir cualquiera, así que **no se confía en su código**. Se ejecuta aislado, en WebAssembly:

| Riesgo | Qué lo impide |
|---|---|
| Leer archivos, usar la red o abrir programas | No existe ninguna función que se lo permita. Un módulo que la pida no se carga |
| Colgar el simulador | Si un tick no termina en 5 segundos, la simulación se detiene y nombra al módulo |
| Agotar la memoria | Tope de 256 MB por cada grupo de mundos |
| Romper la simulación con valores inválidos | Se revisan sus fuerzas. Si no son números finitos, se detiene y lo informa |
| Escribir fuera de su carpeta al instalar | Se rechazan las rutas absolutas, las que suben de carpeta y los enlaces |
| Conectarse a un cerebro ajeno | La dirección la pone el experimento, nunca el módulo. Fuera del propio equipo se pide confirmación |

**Abrir un estado ajeno también es seguro.** Un estado incluye los módulos que usaba, y su código se ejecuta con el mismo aislamiento.

Queda un riesgo conocido: los modelos los lee MuJoCo, que está escrito en C y no se diseñó para archivos malintencionados. Conviene importar modelos de fuentes conocidas.

## Resultados repetibles y estados guardados

Las [reglas del motor](desarrollo.md#reglas-que-no-se-pueden-romper) valen también con módulos, y se cumplen sin que el autor haga nada:

- **Sin acceso a relojes ni a azar propio.** El azar sale de la semilla, como en las capas incluidas.
- **El reparto de mundos es fijo.** No depende de los hilos del equipo.
- **Guardar no requiere código.** La memoria del módulo es su estado completo: el simulador la copia y la restaura entera. Olvidarse de guardar algo es imposible.
- **Mirar no modifica.** Los dibujos se calculan sobre una copia.

Un estado guardado incluye la descripción y el código de los módulos que usa. Se puede abrir aunque después se actualicen o se borren.

Un cerebro externo queda fuera de estas garantías, porque es otro programa. Para eso está la grabación.

## Límites

- **Velocidad.** En las pruebas, una capa como módulo rinde lo mismo que una incluida. [Mediciones](investigacion/08-modulos.md#mediciones).
- **Solo CPU.** WebAssembly no se ejecuta en la tarjeta gráfica. En el futuro modo NVIDIA, una capa de este tipo obligaría a copiar datos en cada tick, así que se avisará antes de iniciar. Las capas pesadas para GPU se integran en el propio simulador, como explica la [guía de desarrollo](desarrollo.md#agregar-una-capa).
- **Las capas no se hablan entre sí.** Se combinan sumando sus fuerzas. Compartir datos, como la densidad del agua o la humedad, llega con las fases de [agua](plan.md#fase-4-agua) y [suelo](plan.md#fase-5-suelo), y los módulos lo recibirán en una versión nueva del contrato.
- **Cuerpos con huesos y tendones.** Se simulan, pero el visor todavía no dibuja mallas ni tendones. Hace falta para ver un cuerpo anatómico, y está en el plan.
