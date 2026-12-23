# Crear experimentos

Un experimento son dos archivos de texto:

| Archivo | Carpeta | Qué define |
|---|---|---|
| Experimento, `.toml` | `experimentos/` | Cuántos mundos, cómo empiezan, quién mueve el cuerpo, qué capas hay y qué se mide |
| Modelo, `.xml` | `modelos/` | El cuerpo y el entorno: formas, masas, articulaciones y motores |

Varios experimentos pueden compartir un modelo. No hay que compilar nada: al guardar el archivo, alcanza con pulsar **Recargar** en el panel.

- [Ejemplo: ¿cuánto viento aguanta?](#ejemplo-cuánto-viento-aguanta)
- [Referencia del experimento](#referencia-del-experimento)
- [Modelos](#modelos)
- [Elegir el tick](#elegir-el-tick)
- [Experimentos incluidos](#experimentos-incluidos)

## Ejemplo: ¿cuánto viento aguanta?

Queremos saber con cuánto viento lateral se cae el cuadrúpedo. Se guarda esto como `experimentos/viento-lateral.toml`:

```toml
nombre = "Cuadrúpedo con viento lateral"
descripcion = "¿Cuánto viento aguanta sin caerse?"
modelo = "../modelos/cuadrupedo.xml"
pose = "de-pie"
mundos = 16
semilla = 7
variacion = { posicion = 0.05, velocidad = 0.2 }

[control]
tipo = "senoidal"
frecuencia = 3.0
centro = [0.0, 0.8, -1.45]
amplitud = [0.0, 0.2, 0.3]
fase = [0.0, 0.0, 0.25, 0.0, 0.5, 0.75, 0.0, 0.5, 0.75, 0.0, 0.0, 0.25]

[capas.viento]
velocidad = [0.0, 6.0, 0.0]
```

Se puede mirar en el panel, o medir sin visor:

```bash
cargo run --release --bin simulador-cli -- experimentos/viento-lateral.toml --segundos 20
```

De pie, su centro de masa está a unos 0,29 m. Con 16 mundos que empiezan en posturas distintas, la altura mínima dice si se cayó alguno:

| Viento | Altura mínima a los 20 s | Resultado |
|---:|---:|---|
| 0 m/s | 0,293 m | Todos en pie |
| 6 m/s | 0,292 m | Todos en pie, pero desviados hacia un lado |
| 12 m/s | 0,122 m | Caídos |

## Referencia del experimento

Los nombres se escriben sin tildes. Una clave desconocida o mal escrita es un error, no se ignora.

### General

| Clave | Tipo | Si falta | Significado |
|---|---|---|---|
| `nombre` | texto | **obligatorio** | Aparece en el panel y da nombre a la carpeta de sus estados |
| `modelo` | ruta | **obligatorio** | Archivo del modelo, relativo a la carpeta del experimento, o el cuerpo de un [módulo](modulos.md#usarlo-en-un-experimento): `"autor/modulo:pieza"` |
| `descripcion` | texto | vacío | Se muestra debajo de la lista |
| `pose` | texto | la del modelo | Postura inicial, por nombre. Tiene que estar definida en el modelo |
| `mundos` | entero | 1 | Copias independientes |
| `semilla` | entero | 0 | Origen de todos los números al azar |
| `paso` | segundos | el del modelo | Duración de un tick |
| `hilos` | entero | 0, todos los permitidos | Hilos de CPU. No cambia el resultado |

### `[[agrega]]`

Suma otro modelo a la escena. Se repite una vez por cada uno:

```toml
modelo = "../modelos/humanoide.xml"

[[agrega]]
modelo = "luis/terrenos:dunas"

[[agrega]]
modelo = "../modelos/brazo.xml"
nombre = "mesa"
posicion = [2.0, 0.0, 0.0]
```

| Clave | Si falta | Significado |
|---|---|---|
| `modelo` | **obligatorio** | Un archivo o el cuerpo de un módulo, igual que el principal |
| `nombre` | el del archivo o la pieza | Va delante de todos sus nombres, como en `mesa/cubo`. No se puede repetir |
| `posicion` | `[0, 0, 0]` | Dónde queda su origen, en metros |
| `entorno` | según la clase | Qué pasa con el suelo, las paredes y las luces que trae |

| `entorno` | Qué hace | Es lo normal en |
|---|---|---|
| `"no"` | No lo trae: usa el suelo que ya hay | Archivos sueltos, y modelos de clase `criatura` u `objeto` |
| `"reemplaza"` | Lo pone en lugar del que tiene el principal | Modelos de clase `escenario` |
| `"suma"` | Quedan los dos | |

El entorno es lo que está fijo al mundo **sin formar parte de un `<body>`**. Una mesa definida como cuerpo se trae siempre.

- **El principal es `modelo`.** Conserva sus nombres, va primero y es el que se mide y sigue la cámara. Sus opciones valen para toda la escena: tick, gravedad, integrador. Las de los demás se ignoran, así que si uno necesita un tick más corto hay que indicarlo con `paso`.
- **Motores:** los del principal y después los de cada agregado, en el orden del archivo. Las listas de un control senoidal los recorren todos.
- **Nombres:** en `pose`, `[variacion.objetos]`, las medidas y los nervios se usan completos. En una clave de TOML van entre comillas: `"mesa/cubo" = [0.01, 0.01, 0]`.
- **Contactos declarados:** si un modelo pierde su suelo, pierde también los `<pair>` que lo nombran. Una criatura que solo toque el suelo así lo atravesaría.
- **Sensores y tendones que usan su propio suelo:** es un error, y se resuelve con `entorno = "suma"`.

### `variacion`

Diferencias al empezar, entre mundos y entre [intentos](#intentos). Cada articulación recibe un valor al azar entre −*n* y *n*.

| Clave | Si falta | Significado |
|---|---|---|
| `posicion` | 0 | En radianes para articulaciones que giran, en metros para las que se deslizan |
| `velocidad` | 0 | Lo mismo, por segundo |

Esas dos no afectan a los cuerpos sueltos ni a las articulaciones esféricas. Los cuerpos sueltos se corren por su nombre, en metros por eje, sin girarlos:

```toml
[variacion.objetos]
cubo = [0.01, 0.01, 0]
```

### `[control]`

Mueve los motores mientras no haya una red entrenada.

| `tipo` | Claves | Comportamiento |
|---|---|---|
| `"ninguno"` | | Los motores reciben cero. Es lo que ocurre si falta la sección |
| `"azar"` | `amplitud`, `periodo` | Órdenes al azar, distintas en cada mundo |
| `"senoidal"` | `frecuencia`, `amplitud`, `centro`, `fase` | Una onda por motor, igual en todos los mundos |
| `"cerebro"` | `nervios`, `direccion`, `cada_ms`, `grabar` | Lo mueve otro programa: ver [Conectar un cerebro](cerebros.md) |
| `"grabacion"` | `archivo` | Repite lo que ordenó un cerebro en una sesión guardada |

**Al azar.** `amplitud` va de 0 a 1 y es la fracción que se usa del rango de cada motor; si falta, 0,5. `periodo` son los segundos que se mantiene cada orden; si falta, 0,1. Con cero cambia en cada tick.

**Senoidal.** Cada motor recibe `centro + amplitud · sen(2π · (frecuencia · t + fase))`:

- `frecuencia` es un número, en ciclos por segundo.
- `amplitud`, `centro` y `fase` son listas, en el orden de los motores del modelo. `centro` y `fase` son opcionales y valen cero. En el panel se ven, pero se cambian en el archivo.
- Si una lista es más corta que la cantidad de motores, **se repite**. En el ejemplo, los tres valores de `centro` corresponden a abducción, cadera y rodilla, y se repiten en las cuatro patas.
- `fase` se mide en vueltas: 0,5 es media onda de desfase. Es lo que hace que las patas se muevan en diagonal.

El efecto de una orden depende del motor: en uno de posición es un ángulo objetivo, en uno de fuerza es un empuje.

### `[capas.<nombre>]`

Una capa existe solo si está su sección. Si falta, no consume memoria ni tiempo de cálculo.

La misma capa se puede usar varias veces. Cada una lleva un nombre a elección, en minúsculas sin tildes, y `usa` dice qué capa es:

```toml
[capas.viento]
velocidad = [3.0, 0.0, 0.0]

[capas.rafaga]
usa = "viento"
velocidad = [0.0, 5.0, 0.0]
```

Sin `usa`, es la capa que se llama igual que la sección. Las fuerzas de todas se suman, así que el orden en el archivo no importa.

### `[capas.viento]`

| Clave | Si falta | Significado |
|---|---|---|
| `velocidad` | `[0, 0, 0]` | Hacia dónde sopla, en m/s: `[x, y, z]`, con z hacia arriba |
| `densidad` | 1,204 | Densidad del aire en kg/m³. La del nivel del mar a 20 °C |
| `arrastre` | 0,47 | Coeficiente de arrastre. El de una esfera lisa |
| `exponente` | 0 | De 0 a 1. Cero da viento uniforme. Con 0,2 el viento medio disminuye al acercarse al suelo |
| `altura` | 10 | Altura positiva en metros a la que se alcanza la velocidad indicada |
| `turbulencia` | 0 | Desviación típica longitudinal en m/s. Cero desactiva la turbulencia |
| `escala` | 10 | Longitud positiva en metros. Cuanto mayor sea, más lentas serán las fluctuaciones |
| `rafaga` | 0 | Aumento máximo en m/s. Cero desactiva las ráfagas |
| `frecuencia` | 0,2 | Tasa de inicio por segundo mientras no hay otra ráfaga |
| `duracion` | 1 | Duración positiva de cada ráfaga en segundos |

La [turbulencia y las ráfagas](investigacion/06-atmosfera.md#v1-en-detalle) siguen la dirección del viento o el eje +x si está en calma. Con velocidad cero, el aire igual frena lo que se mueve. Para simular en el vacío hay que quitar la sección.

### `[capas.agua]`

Una superficie horizontal separa el agua del aire. Solo la parte sumergida de cada forma desplaza agua. Si un cuerpo tiene la mitad de la densidad del agua, flota con la mitad de su volumen bajo la superficie.

```toml
[capas.agua]
nivel = 1.4
corriente = [0.25, 0.0, 0.0]
```

| Clave | Si falta | Significado |
|---|---|---|
| `nivel` | 0 | Altura de la superficie en metros sobre el eje z |
| `corriente` | `[0, 0, 0]` | Velocidad uniforme del agua en m/s, en los ejes x, y, z |
| `densidad` | 1000 | Densidad en kg/m³. Con cero se anulan las fuerzas del agua |
| `arrastre` | 0,47 | Coeficiente de arrastre. Con cero solo queda el empuje de Arquímedes |
| `gravedad` | 9,81 | Magnitud de la gravedad vertical en m/s². Si se cambia en el modelo, hay que poner aquí la misma magnitud |

Usa esferas, elipsoides, cajas, cilindros o cápsulas visibles. Si dos formas se solapan se cuenta dos veces el volumen común. Evita activar también el fluido global de MuJoCo o compensar el peso con `gravcomp`, porque se sumarían los efectos. El visor todavía no dibuja el agua. Las marcas azules del ejemplo son fijas y corresponden al nivel de 1,4 m.

### `[capas.arena]`

Debajo de cierta altura todo es arena suelta y seca, que resiste lo que se hunde o se arrastra. No quedan huellas ni pozos.

```toml
[capas.arena]
altura = 0.03
```

| Clave | Si falta | Significado |
|---|---|---|
| `altura` | 0 | Dónde está la superficie, en metros sobre el eje z |
| `densidad` | 1500 | Densidad en kg/m³, con los huecos entre granos incluidos |
| `friccion_interna` | 0,6 | Entre granos, de 0 a 0,9: la tangente del ángulo de la pendiente más empinada que se sostiene. Es lo que más endurece el suelo |
| `friccion` | 0,4 | Con los cuerpos. Nunca supera a la interna |

- **El suelo rígido sigue estando.** Con el suelo del modelo en 0, `altura = 0.03` es una capa de 3 cm de arena sobre piso firme. Para arena profunda hay que bajar el piso, como en [`arena.xml`](../modelos/arena.xml).
- **No se dibuja.** Para ver la superficie, el modelo puede incluir un plano que no choque: `contype="0" conaffinity="0"`.
- **Las formas** son las mismas que alcanza el agua: esferas, elipsoides, cajas, cilindros y cápsulas visibles.
- **El tick:** hasta 4 ms anda bien. Los pies muy livianos que cargan mucho peso piden uno más corto. Los límites están en [Suelo](investigacion/04-suelo.md#límites).

### `[medidas.<nombre>]`

Un **medidor** calcula algo sobre lo que ocurre, sin tocar la física. Se ve en el panel y al terminar sin visor, y un [cerebro](cerebros.md) lo puede sentir como el canal `medida/<nombre>/…`.

El nombre es a elección y `usa` dice qué medidor es, igual que en las capas:

```toml
[medidas.tarea]
usa = "llevar"
objeto = "cubo"
destino = "destino"
mano = "agarre"
```

### Medidor `llevar`

Dice cuánto falta para dejar un objeto en su lugar, y si ya se logró.

| Clave | Si falta | Significado |
|---|---|---|
| `objeto` | **obligatoria** | Cuerpo que hay que mover |
| `destino` | **obligatoria** | Cuerpo que marca dónde tiene que quedar el centro del objeto |
| `mano` | **obligatoria** | Cuerpo que marca el centro del agarre |
| `radio` | 0,04 | A cuántos metros del destino se da por bueno |
| `separacion` | 0,08 | Cuántos metros tiene que apartarse la mano para contar que lo soltó |

| Medida | Qué es |
|---|---|
| `mano` | Distancia de la mano al objeto, en metros |
| `distancia` | Distancia del objeto a su destino, en metros |
| `altura` | Cuánto más alto que el destino está el objeto, en metros |
| `logrado` | 1 si el objeto está en su lugar, quieto y sin la mano cerca. Si no, 0 |

Pasar por encima o sostenerlo ahí no cuenta. Tampoco se recuerda: si después el objeto se cae, vuelve a ser 0.

### Medidores de tareas

Dicen cuánto falta para algo que un cuerpo tiene que lograr. Todos entregan además `logrado`, que vale 1 mientras se cumple.

| Medidor | Para qué | Obligatorias | Opcionales, y su valor si faltan |
|---|---|---|---|
| `llegar` | Poner un cuerpo donde está otro | `cuerpo`, `destino` | `radio` 0,05 m; `plano` no: con `true`, la altura no cuenta |
| `erguido` | Mantener un cuerpo alto y derecho | `cuerpo` | `altura` 0 m, la mínima; `inclinacion` 20°, la máxima |
| `mirar` | Apuntar un cuerpo, hacia su propio +x, a una cosa | `cuerpo`, `objeto` | `margen` 15° |
| `sostener` | Tener un objeto en el aire y en la mano | `objeto`, `mano` | `altura` 0 m, la mínima del objeto; `radio` 0,06 m, lo más lejos de la mano |

| Medida | La entrega | Qué es |
|---|---|---|
| `distancia` | `llegar` | Metros que faltan |
| `altura`, `inclinacion`, `adelante` | `erguido` | Altura del cuerpo, cuánto se aparta de la vertical y cuánto de eso es hacia adelante. Hacia atrás es negativo |
| `angulo`, `derecha`, `arriba` | `mirar` | Cuánto se desvía, y hacia dónde queda la cosa. A la izquierda y abajo es negativo |
| `mano`, `altura` | `sostener` | Distancia del objeto a la mano, y su altura |

Miden **este instante**: pasar un momento por el lugar ya cuenta como logrado. Para exigir que se mantenga, hay que contar el tiempo fuera, o usar `llevar`, que pide además que el objeto esté quieto y suelto.

La distancia no dice quién hizo el trabajo: una mano que cuelga puede quedar cerca del objeto sin haber hecho nada. Conviene comparar siempre con el cuerpo relajado, y cambiar el objeto de lugar.

### `[intentos]`

Con esta sección, la tarea se repite: cada mundo vuelve a empezar por su cuenta al lograrla o al agotarse el tiempo. Se cuentan los aciertos.

```toml
[intentos]
logro = "medida/tarea/logrado"
segundos = 10
tras_lograrlo = 1
```

| Clave | Si falta | Significado |
|---|---|---|
| `logro` | **obligatoria** | Medida que dice si se logró. Cuenta en cuanto es mayor que cero |
| `segundos` | **obligatoria** | Lo que dura un intento sin éxito |
| `tras_lograrlo` | 1 | Segundos que sigue después de lograrlo, para que un cerebro llegue a sentirlo |

- **Qué vuelve a empezar:** la postura, los cuerpos sueltos y lo que las capas recuerden de ese mundo. El tiempo sigue corriendo y un cerebro conserva lo que vivió.
- **Qué cambia en cada uno:** la [variación](#variacion). Sale de la semilla, el mundo y el número de intento, así que repetir la simulación da los mismos intentos.
- **Cuándo se revisa:** junto con cada decisión del control, o cada 20 ms si no hay. Un intento puede durar un poco más de lo indicado si el control decide pocas veces.

### `[requiere]`

Los [módulos](modulos.md) que hacen falta y la versión mínima compatible de cada uno. Es opcional: sirve para que el mensaje de error sea claro.

```toml
[requiere]
"ejemplo/tentetieso" = "1.0"
```

## Modelos

Los cuerpos usan **MJCF**, el formato de MuJoCo, [documentado en su sitio](https://mujoco.readthedocs.io/en/stable/XMLreference.html). También se pueden cargar archivos URDF. Este es un modelo completo, una pelota que cae:

```xml
<mujoco model="pelota">
  <option timestep="0.002"/>
  <worldbody>
    <geom name="suelo" type="plane" size="0 0 0.1"/>
    <body name="pelota" pos="0 0 2">
      <freejoint/>
      <geom type="sphere" size="0.2" mass="0.5" rgba="0.9 0.7 0.2 1"/>
    </body>
  </worldbody>
</mujoco>
```

Lo que conviene saber para este simulador:

- **Unidades:** metros, kilogramos y segundos. El eje z apunta hacia arriba. Los ángulos van en grados, salvo que el modelo indique otra cosa.
- **Un solo ejemplar:** el modelo describe un mundo. Las copias las crea el simulador.
- **Primer cuerpo:** el panel mide y sigue al primero que aparece en el archivo. Conviene que sea la criatura.
- **Poses:** se definen con `<keyframe><key name="de-pie" qpos="…"/></keyframe>`, y se eligen con `pose`.
- **Motores:** el orden dentro de `<actuator>` es el que usan las listas del control. Conviene definir `ctrlrange`: es el rango que recorren las órdenes al azar. Sin él se usa de −1 a 1.
- **Lo que se ve:** todas las formas, incluidas las mallas y los relieves (`hfield`), y los tendones y músculos con recorrido, con el color y el grosor (`width`) que indique el modelo. No se ven las texturas, la transparencia, ni las telas y los cuerpos blandos (`flex` y `skin`).
- **Mallas:** se cargan de archivos `.obj`, `.stl` o `.msh`, relativos al modelo o a su `meshdir`. Como ejemplo está [`musculos.xml`](../modelos/musculos.xml). Una malla choca con su envoltura convexa, y no la alcanzan el viento, el agua ni la arena.
- **Relieves:** cada mundo muestra el suyo, y se separan para que no se encimen.
- **Formas auxiliares:** las del grupo 3 en adelante y las de opacidad cero no se dibujan ni reciben la fuerza del viento, del agua o de la arena. Vale también para los tendones.
- **Autoría:** si el modelo viene de otro lado, hay que conservar su licencia dentro del archivo, como en `humanoide.xml`.

Antes de usar un modelo nuevo conviene mirarlo en el panel sin control ni capas. Tiene que caer y quedar quieto: si tiembla o sale despedido, hay un problema de contactos, de masas o de tick.

## Elegir el tick

Es el equilibrio más importante entre precisión y velocidad. Los experimentos incluidos usan de 1 a 5 ms.

- **Más corto** hace falta con golpes fuertes, cuerpos muy livianos o motores muy rígidos.
- **Más largo** es más rápido, hasta que la simulación se vuelve inestable. El humanoide incluido, que usa 5 ms, da valores inválidos con 50 ms.

Para comprobar que un tick alcanza, se repite el experimento con la mitad y se comparan los resultados. En movimientos caóticos las trayectorias se separan siempre, así que hay que comparar promedios entre muchos mundos.

El tick es parte del experimento: cambiarlo cambia los resultados. La velocidad de reproducción, en cambio, no los cambia.

## Experimentos incluidos

| Archivo | Qué muestra | Motores |
|---|---|---:|
| `01-caida.toml` | Cinco formas en caída libre, rebotes y rodadura | |
| `02-plano-inclinado.toml` | La fricción decide qué bloque resbala | |
| `03-pendulo.toml` | Caos con energía constante, en 16 mundos casi iguales | |
| `04-viento.toml` | Tres pelotas del mismo tamaño y distinta masa en el viento | |
| `05-cuadrupedo.toml` | Trote con un ritmo fijo, sin red neuronal | 12 |
| `06-humanoide.toml` | Movimientos al azar: el punto de partida del aprendizaje | 21 |
| `07-cerebro.toml` | Un humanoide movido por otro programa. Necesita [un cerebro](cerebros.md) en marcha | 21 |
| `08-llevar.toml` | Un brazo que tiene que tomar un cubo y dejarlo en una bandeja, una y otra vez. También [necesita un cerebro](cerebros.md#una-tarea-llevar-un-cubo) | 11 |
| `09-agua.toml` | Tres esferas en una corriente. Una flota, otra queda suspendida y la tercera se hunde | |
| `10-rafagas.toml` | Pelotas a distintas alturas con turbulencia y ráfagas | |
| `11-musculos.toml` | Un brazo con huesos y músculos que levanta una pesa con un ritmo fijo | 6 |
| `12-arena.toml` | Bolas y placas que se hunden en arena, y una bola enterrada que sale al arrastrarla | 1 |
| `13-carro.toml` | Un péndulo casi vertical sobre un carro que va y viene | 1 |
| `14-saltador.toml` | Una pata que se recoge y se estira para saltar | 2 |
| `15-serpiente.toml` | Una onda recorre el cuerpo, que avanza sobre rodillos | 6 |
| `16-pez.toml` | Un pez sumergido que avanza con la cola. Usa el agua de MuJoCo, no la capa | 3 |
| `18-equilibrio.toml` | Una red entrenada sostiene el péndulo del carro. [Hay que ponerla en marcha](investigacion/03-aprendizaje.md#ver-lo-que-aprendió) | 1 |

![Tres pelotas de distinta masa llevadas por el viento](imagenes/viento.webp)

![Un brazo con huesos y músculos levanta una pesa](imagenes/musculos.webp)
