# Módulos

Cómo se añaden al simulador cuerpos, capas, controles y herramientas hechos por otras personas, y cómo conectarle un cerebro que vive en otro programa.

> **Construido en parte.**
>
> | Ya funciona | Todavía no |
> |---|---|
> | Importar módulos con **cuerpos, experimentos y nervios**, desde el panel o la consola | Módulos con **código**: capas, controles, medidores y herramientas |
> | Usar sus piezas en experimentos propios, y [combinarlas](#combinar-modelos) en una escena | `modulo nuevo` y `modulo empaquetar` |
> | [Conectar un cerebro](cerebros.md) | |
>
> Un módulo con código se rechaza con un mensaje que lo explica. El orden de trabajo está en el [plan](plan.md#módulos-y-conexiones).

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

**Ya funciona**, salvo las capas de módulos:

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
- `[requiere]` es opcional, e indica la versión mínima compatible. Con `"1.2"` sirve la 1.3, pero no la 1.1 ni la 2.0. Antes de la 1.0, tampoco sirve otra versión menor. Si falta el módulo, el panel dice cuál es.
- Dentro de un módulo, un experimento también puede nombrar sus propios archivos con una ruta, como `../modelos/planeador.xml`.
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

La `clase` del modelo en `modulo.toml` decide qué pasa con su suelo. El de un `escenario` ocupa el lugar del que traía la criatura, y una `criatura` o un `objeto` no traen el suyo. Se puede cambiar en cada experimento: todas las claves están en [Crear experimentos](experimentos.md#agrega).

El estado guardado incluye la escena ya unida, así que se abre sin ninguno de los módulos.

## Importar un módulo

| Desde | En el panel | Sin visor |
|---|---|---|
| Un `.zip` o una carpeta | **Módulos…**, escribir la ruta y **Revisar**. También se puede soltar el archivo sobre la ventana | `simulador-cli modulo instalar termicas.zip` |
| Una dirección de GitHub | **Módulos…**, pegar la dirección y **Revisar** | `simulador-cli modulo instalar https://github.com/…` |
| A mano | Copiar la carpeta en `modulos/autor/modulo` y pulsar **Recargar** | Lo mismo |

El `.zip` puede tener `modulo.toml` en la raíz o dentro de una única carpeta. Es la forma de los que genera GitHub, así que **cualquier repositorio con un `modulo.toml` se puede importar tal cual**.

La dirección puede llevar a una carpeta del repositorio o a una versión concreta, copiada del navegador: `https://github.com/autor/repositorio/tree/v1.0/carpeta`. Los repositorios privados no se pueden descargar así: hay que bajar el `.zip` a mano.

<img src="imagenes/modulos.webp" alt="Un módulo revisado antes de instalarlo" width="534">

Antes de instalar se muestra el nombre, la autoría, la licencia, qué piezas trae y si contiene código. Nada se descarga ni se actualiza sin que alguien lo pida.

Una vez instalado, sus experimentos aparecen en la lista del panel, debajo de los propios. En la consola se nombran igual que en los archivos:

```bash
cargo run --release --bin simulador-cli -- ejemplo/tentetieso:enderezarse
```

| Comando | Qué hace |
|---|---|
| `simulador-cli modulo lista` | Muestra los instalados |
| `simulador-cli modulo quitar autor/modulo` | Borra uno. En el panel, **Módulos… → Quitar…** |

Los módulos quedan en la carpeta `modulos/`, que Git no guarda. Instalar otra versión reemplaza a la anterior. Uno con errores se ignora, con un aviso, y los demás siguen funcionando.

### Crear uno

El punto de partida es [`ejemplos/modulo`](../ejemplos/modulo): un cuerpo y un experimento, en tres archivos. Se copia, se cambia y se prueba sin instalarlo:

```bash
cargo run --release --bin simulador-cli -- modulo comprobar ejemplos/modulo
```

Eso revisa la descripción, compila cada cuerpo y prepara cada experimento. Para compartirlo alcanza con subir la carpeta a GitHub.

[`cuerpo-humano`](../cuerpo-humano/README.md) es un ejemplo grande, con varias escenas, nervios y medidas. Sus archivos los escribe un programa de Python, lo que conviene cuando un mismo cuerpo aparece en muchos de ellos.

Más adelante, junto con los módulos con código:

| Comando | Qué hará |
|---|---|
| `simulador-cli modulo nuevo mi-capa` | Crear la carpeta con un ejemplo que ya funciona |
| `simulador-cli modulo empaquetar` | Generar el `.zip` |

No hay un catálogo central. Para empezar alcanza con compartir direcciones. Si hiciera falta, una lista en un repositorio público no cambiaría nada de lo anterior.

## Canales: el idioma común

Cada cosa que se puede leer o mover tiene un nombre estable, una unidad y un tamaño. Es el **canal**.

| Canal | Qué es | Unidad |
|---|---|---|
| `articulacion/rodilla/angulo` y `…/velocidad` | Estado de una articulación | rad y rad/s, o m y m/s |
| `cuerpo/cabeza/posicion`, `…/rotacion`, `…/velocidad`, `…/giro` | Movimiento de un cuerpo | m, cuaternión, m/s, rad/s |
| `cuerpo/cabeza/giro_propio`, `…/aceleracion_propia`, `…/contacto` | Lo que siente ese cuerpo, sin definir sensores | rad/s, m/s², N |
| `sensor/palma` | Un sensor definido en el modelo: tacto, aceleración, fuerza | La del sensor |
| `musculo/soleo/largo`, `…/velocidad`, `…/fuerza` | Lo que sienten el huso muscular y el tendón | m, m/s, N |
| `motor/soleo` | Orden a un motor o músculo. El único que se escribe | La del motor |
| `medida/columna/cuerpos-dentro` | Lo que calcula un medidor. Las de las capas todavía no existen | La declarada |

Los usan todos por igual: módulos, cerebros externos, gráficos, exportaciones y, más adelante, el entrenamiento en Python. Por eso conectar una herramienta nueva es elegir canales, no escribir un adaptador para cada caso.

Solo se calculan y copian los canales que alguien pidió. `simulador-cli <experimento> --canales` muestra los que hay.

## Conectar un cerebro externo

Un cerebro puede ser otro programa, en cualquier lenguaje y con su propio ritmo de cálculo. El caso de referencia es [human-brain-little](https://github.com/megidragon/human-brain-little), una red de neuronas de impulsos con receptores y músculos anatómicos. Ya funciona como servidor y espera que un mundo se conecte, así que **el simulador se conecta a él como un mundo más**, con el mismo protocolo.

```toml
nombre = "Primeros movimientos"
modelo = "megidragon/cuerpo-humano:sentado"
pose = "sentado"

[control]
tipo = "cerebro"
direccion = "127.0.0.1:8765"
nervios = "megidragon/cuerpo-humano:sentado"
cada_ms = 20
grabar = true
```

**Ya funciona**, con los nervios como un archivo suelto o como una pieza de un módulo. Cómo usarlo, el archivo de nervios, el ritmo, las grabaciones y el protocolo están en [Conectar un cerebro](cerebros.md).

Lo que añaden los módulos es poder compartir un cuerpo junto con sus nervios, como en el ejemplo. El de ahí existe: [`cuerpo-humano`](../cuerpo-humano/README.md) es una persona con los mismos 40 músculos que esa red, sus sentidos y varias escenas para enseñarle.

Para un cuerpo con más detalle existe [MyoFullBody](https://github.com/MyoHub/myo_sim), un modelo anatómico para MuJoCo con 123 articulaciones y 416 músculos, con licencia Apache 2.0. Habría que escribir la correspondencia entre esos músculos y los 40 de la red.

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

Un módulo lo puede escribir cualquiera. Los que se admiten hoy son solo archivos, y no pueden salir de su carpeta:

| Riesgo | Qué lo impide |
|---|---|
| Escribir fuera de su carpeta al instalar | Se rechazan las rutas absolutas, las que suben de carpeta y los enlaces |
| Leer archivos del equipo | Se revisa cada ruta de `modulo.toml`, de los experimentos y de los modelos, también en los archivos que un modelo incluye |
| Llenar el disco | Tope de 512 MB y 10 000 archivos, contados al descomprimir |
| Conectarse a otro equipo | Un experimento de un módulo solo puede usar un cerebro del propio equipo. Para otro, la dirección se escribe en el panel |
| Descargar de un sitio cualquiera | Solo desde GitHub, por conexión cifrada |

Queda un riesgo conocido: los modelos los lee MuJoCo, que está escrito en C y no se diseñó para archivos malintencionados. Conviene importar modelos de fuentes conocidas.

Cuando se admita código, **tampoco se confiará en él**. Se ejecutará aislado, en WebAssembly:

| Riesgo | Qué lo impide |
|---|---|
| Leer archivos, usar la red o abrir programas | No existe ninguna función que se lo permita. Un módulo que la pida no se carga |
| Colgar el simulador | Si un tick no termina en 5 segundos, la simulación se detiene y nombra al módulo |
| Agotar la memoria | Tope de 256 MB por cada grupo de mundos |
| Romper la simulación con valores inválidos | Se revisan sus fuerzas. Si no son números finitos, se detiene y lo informa |

**Abrir un estado ajeno también será seguro.** Un estado incluirá los módulos que usaba, y su código se ejecutará con el mismo aislamiento.

## Resultados repetibles y estados guardados

Un estado guardado incluye el cuerpo ya preparado, así que se puede abrir aunque el módulo se actualice o se borre. La excepción son los **nervios**: para seguir con un cerebro hace falta su archivo, igual que cuando no viene de un módulo.

Con módulos con código, las [reglas del motor](desarrollo.md#reglas-que-no-se-pueden-romper) se cumplirán sin que el autor haga nada:

- **Sin acceso a relojes ni a azar propio.** El azar sale de la semilla, como en las capas incluidas.
- **El reparto de mundos es fijo.** No depende de los hilos del equipo.
- **Guardar no requiere código.** La memoria del módulo es su estado completo: el simulador la copia y la restaura entera. Olvidarse de guardar algo es imposible.
- **Mirar no modifica.** Los dibujos se calculan sobre una copia.

Un estado guardado incluirá también la descripción y el código de los módulos que usa.

Un cerebro externo queda fuera de estas garantías, porque es otro programa. Para eso está la grabación.

## Límites

- **Velocidad.** En las pruebas, una capa como módulo rinde lo mismo que una incluida. [Mediciones](investigacion/08-modulos.md#mediciones).
- **Solo CPU.** WebAssembly no se ejecuta en la tarjeta gráfica. En el futuro modo NVIDIA, una capa de este tipo obligaría a copiar datos en cada tick, así que se avisará antes de iniciar. Las capas pesadas para GPU se integran en el propio simulador, como explica la [guía de desarrollo](desarrollo.md#agregar-una-capa).
- **Las capas no se hablan entre sí.** Se combinan sumando sus fuerzas. Compartir datos, como la densidad del agua o la humedad, llega con las fases de [agua](plan.md#fase-4-agua) y [suelo](plan.md#fase-5-suelo), y los módulos lo recibirán en una versión nueva del contrato.
- **Aspecto.** El visor dibuja huesos, tendones y músculos, pero no texturas. Los colores salen del modelo.
