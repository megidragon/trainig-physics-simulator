# Conectar un cerebro

Un **cerebro** es otro programa que siente un cuerpo simulado y lo mueve. Puede estar en cualquier lenguaje, usar su propia tarjeta gráfica y tardar lo que necesite. El simulador se conecta a él, le cuenta lo que siente el cuerpo y aplica lo que responde.

- [Probarlo en un minuto](#probarlo-en-un-minuto)
- [Con human-brain-little](#con-human-brain-little)
- [Una tarea: llevar un cubo](#una-tarea-llevar-un-cubo)
- [El experimento](#el-experimento)
- [Los nervios](#los-nervios)
- [Canales](#canales)
- [El ritmo](#el-ritmo)
- [Guardar, repetir y continuar](#guardar-repetir-y-continuar)
- [Escribir un cerebro propio](#escribir-un-cerebro-propio)
- [Problemas frecuentes](#problemas-frecuentes)
- [Límites](#límites)

## Probarlo en un minuto

El proyecto incluye un cerebro de ejemplo que no aprende: mece brazos y piernas con un ritmo fijo. Solo necesita Python 3.

1. Ponerlo en marcha en una terminal:

   ```bash
   python3 ejemplos/cerebro_minimo.py
   ```

2. En otra, abrir el panel:

   ```bash
   cargo run --release --bin simulador
   ```

3. Elegir «Cerebro externo» y pulsar **Iniciar simulación**.

Al guardar la sesión, el estado aparece con el botón **Repetir**: la reproduce desde el principio, ya sin el cerebro.

![Una sesión grabada que se repite sin el cerebro](imagenes/cerebro.webp)

También funciona sin visor. Lo más rápido para probar un minuto entero:

```bash
cargo run --release --bin simulador-cli -- experimentos/07-cerebro.toml --segundos 60 --guardar minuto
```

```bash
cargo run --release --bin simulador-cli -- estados/cerebro-externo/minuto.simestado --repetir
```

## Con human-brain-little

Probado con el cerebro real: el [informe](investigacion/09-cerebro-real.md) cuenta qué se midió. Desde la carpeta de [human-brain-little](https://github.com/megidragon/human-brain-little), con la red al 5 %:

```bash
python -m cerebro.interfaz --escala 0.05 --puerto 8765 --guardar-en sesiones
```

Con una tarjeta NVIDIA conviene `--escala 0.1 --dispositivo gpu`: es una red del doble de tamaño y va tres veces más rápido.

Después se inicia «Cerebro externo», igual que con el ejemplo. Usa [`nervios/humanoide.toml`](../nervios/humanoide.toml), que conecta esto:

| El cerebro siente | El cerebro mueve |
|---|---|
| Ángulo y velocidad de codos, hombros, caderas, rodillas, tobillos y tronco | El par de esas mismas articulaciones |
| Giro y aceleración de la cabeza | |
| Presión en las plantas de los pies y en las palmas | |

El humanoide incluido es sencillo: no tiene cuello, muñecas ni dedos, y usa motores en lugar de músculos. Lo que el cerebro ordene a las partes que faltan se ignora.

**Para enseñarle, conviene el [cuerpo humano](../cuerpo-humano/README.md).** Es un módulo con los 40 músculos de ese cerebro, manos que agarran, piel y ojos, y escenas para aprender a sostener la cabeza, agarrar, comer o caminar. Tiene también una versión de cada una para un maestro, que lleva el cuerpo mientras el cerebro aprende.

**Qué esperar.** Ese cerebro empieza sin saber moverse, y aprende de lo que siente. No recibe premios ni castigos del simulador: su protocolo no los tiene, así que lo bueno y lo malo tienen que llegarle por los sentidos, como el gusto o el dolor.

## Una tarea: llevar un cubo

«Llevar un cubo» es una escena para enseñar a agarrar y mover cosas: un brazo derecho con mano, un cubo y una bandeja donde hay que dejarlo. El panel muestra cuánto falta y si se logró.

![El brazo lleva el cubo a la bandeja](imagenes/llevar.webp)

**La tarea se puede hacer.** El proyecto incluye un cerebro que la resuelve en unos 5 segundos:

```bash
python3 ejemplos/cerebro_brazo.py
```

```bash
cargo run --release --bin simulador-cli -- experimentos/08-llevar.toml --intentos 20
```

```text
intentos: 20 terminados, 19 logrados
```

No aprende: sigue una lista de posturas escritas a mano, y sabe de antemano dónde suele estar el cubo. Sirve para comprobar la escena y como muestra de un intento que sale bien.

**El cuerpo** está simplificado. El torso no se mueve, y el hombro, el codo, la muñeca y los dedos giran en un mismo plano, así que alcanza con cuatro movimientos: hombro, codo, muñeca y dedos. [`nervios/brazo.toml`](../nervios/brazo.toml) usa los nombres de human-brain-little:

| El cerebro siente | El cerebro mueve |
|---|---|
| Ángulo y velocidad de `hombro_D`, `codo_D`, `muneca_D` y `dedos_mano_D` | El par de esas cuatro |
| Presión en la palma, los dedos y el pulgar. Desde unos 60 N, duele | |
| Giro y aceleración de la cabeza | |
| Sabor dulce mientras el cubo está bien puesto | |

**El premio es el sabor dulce.** Llega solo al terminar, y un cerebro que empieza de cero puede no encontrarlo nunca por casualidad. Se puede dar una pista cambiando una línea de los nervios, para que el sabor crezca a medida que el cubo se acerca:

```toml
"gusto.dulce" = { de = "medida/tarea/distancia", rango = [0.0, 0.15], a = [1, 0] }
```

O para enseñar primero algo más fácil, acercar la mano al cubo:

```toml
"gusto.dulce" = { de = "medida/tarea/mano", rango = [0.0, 0.12], a = [1, 0] }
```

**Los intentos se repiten solos.** Al lograrlo, o a los 10 segundos, el brazo y el cubo vuelven al principio, y el cubo aparece hasta 1 cm corrido. El cerebro no se reinicia: conserva lo que vivió y sigue aprendiendo. El panel y la consola cuentan los aciertos en total y en los últimos 100, para ver si mejora.

Después de lograrlo, el intento sigue un segundo más, para que llegue a sentir el sabor. Los tiempos y cuánto se corre el cubo se cambian en el panel o en [el experimento](experimentos.md#intentos).

Correr más el cubo lo hace más difícil. El cerebro de ejemplo no lo ve, así que falla cuando cae lejos de donde lo espera. En 100 intentos seguidos:

| El cubo se corre hasta | Logrados |
|---|---:|
| No se corre | 100 |
| 1 cm | 96 |
| 2 cm | 70 |
| 3 cm | 40 |

> **Qué no se sabe.** Nadie probó todavía si human-brain-little aprende esta tarea. Agarrar es difícil de aprender para cualquier red, y ese cerebro tampoco ve: conoce el cubo solo por el tacto.

## El experimento

```toml
nombre = "Cerebro externo"
modelo = "../modelos/humanoide.xml"
pose = "supine"

[control]
tipo = "cerebro"
nervios = "../nervios/humanoide.toml"
direccion = "127.0.0.1:8765"
cada_ms = 20
grabar = true
```

| Clave | Si falta | Significado |
|---|---|---|
| `nervios` | **obligatoria** | Archivo que une los nombres del cuerpo con los del cerebro, relativo a la carpeta del experimento, o los de un [módulo](modulos.md): `"autor/modulo:pieza"` |
| `direccion` | `127.0.0.1:8765` | Equipo y puerto donde escucha el cerebro |
| `cada_ms` | 20 | Duración de un turno. Tiene que ser múltiplo del tick |
| `grabar` | `true` | Guarda las órdenes dentro del estado, para poder repetir la sesión |

Funciona con un solo mundo. El simulador se conecta a la dirección que diga el archivo: conviene revisarla si el experimento es de otra persona.

## Los nervios

El cerebro habla de `codo_D` y de valores de −1 a 1. El modelo, de `elbow_right` y de radianes. El archivo de nervios une los dos, sin programar:

```toml
formato = 1

# Lo que siente: campo del mensaje = canal del simulador
[siente]
"cabeza.aceleracion" = "cuerpo/head/aceleracion_propia"
"articulaciones.codo_D.angulo" = { de = "articulacion/elbow_right/angulo", rango = [-1.745, 0.873], a = [-1, 1] }
"tacto.0.parte" = { valor = "pie" }
"tacto.0.presion" = { de = "cuerpo/foot_right/contacto", escala = 0.0017 }

# Lo que mueve: motor del simulador = campo de la respuesta
[mueve]
"motor/elbow_right" = "articulaciones.codo_D.par"
"motor/knee_right" = { de = "articulaciones.rodilla_D.par", escala = -1 }
```

| Forma | Significado |
|---|---|
| `"destino" = "origen"` | Copia el valor |
| `{ de = "origen", escala = 40 }` | Lo multiplica. Con −1 invierte el sentido |
| `{ de = "origen", rango = [0, 2.6], a = [-1, 1] }` | Lleva un rango a otro, sin salirse. Cualquiera de los dos puede ir al revés |
| `{ de = "origen", rango = [0, 0.7, 2.4], a = [-1, 0, 1] }` | Lo mismo por tramos, con tres puntos o más: aquí, el medio del cerebro no es el medio del cuerpo |
| `{ de = ["uno", "otro"], … }` | Promedia varios orígenes |
| `{ valor = "pie" }` | Un valor fijo |
| `["uno", { de = "otro", escala = -1 }]` | Arma una lista, elemento por elemento. Solo en `[siente]` |
| `{ ojo = "cuerpo", campo = [210, 160], pixeles = [70, 53] }` | [Lo que ve un ojo](#la-vista). Solo en `[siente]` |

- El destino siempre es la clave, así que no se puede escribir dos veces por error.
- Los puntos separan niveles, y un número es la posición en una lista: `tacto.0.presion` es la presión del primer contacto.
- Un canal con varios valores se envía como lista. Para usar uno solo se agrega `/x`, `/y`, `/z` o su número desde cero.
- Un motor que no figura en `[mueve]` queda en cero.
- Se comprueba al abrir el experimento. Si un canal no existe, el mensaje dice cuál y propone los parecidos.

### La vista

Un ojo es un cuerpo del modelo que mira hacia su propio +x, con la izquierda en +y y arriba en +z. En los nervios se dice cuánto abarca y con cuántos puntos:

```toml
[siente]
"vista.I" = { ojo = "ojo_I", campo = [210, 160], pixeles = [70, 53], no_ve = ["cabeza", "mandibula"] }
```

| Clave | Significado |
|---|---|
| `ojo` | El cuerpo que hace de ojo |
| `campo` | Grados que abarca, de ancho y de alto. Hasta 360 y 180 |
| `pixeles` | Ancho y alto de la imagen |
| `no_ve` | Cuerpos que no aparecen, como la propia cabeza. Opcional |

- **Qué recibe el cerebro:** `{"b64": …, "forma": [alto, ancho], "tipo": "u8"}`, con la claridad de cada punto, de 0 a 255, por filas desde arriba a la izquierda. Es el formato de human-brain-little.
- **Cada punto abarca los mismos grados,** como en una retina, y no como en una foto. Por eso puede ver más de media vuelta.
- **Se calcula en la CPU** con las formas que chocan, así que un cerebro ve lo mismo con el panel, en la consola y en cualquier equipo. De una malla ve la caja que la contiene, y los terrenos importados no los ve.
- **No hay colores ni sombras proyectadas.** El suelo tiene cuadros de medio metro, para que se note que uno avanza.

## Canales

Cada cosa que se puede leer o mover tiene un nombre. Este comando muestra todos los de un experimento, con su unidad y cuántos valores tienen:

```bash
cargo run --release --bin simulador-cli -- experimentos/07-cerebro.toml --canales
```

| Canal | Qué es | Unidad |
|---|---|---|
| `articulacion/<n>/angulo`, `…/velocidad` | Estado de una articulación | rad y rad/s, o m y m/s |
| `cuerpo/<n>/posicion`, `…/rotacion`, `…/velocidad`, `…/giro` | Movimiento, visto desde el mundo | m, cuaternión, m/s, rad/s |
| `cuerpo/<n>/giro_propio` | Lo que mide un giróscopo: adelante, izquierda y arriba del propio cuerpo | rad/s |
| `cuerpo/<n>/aceleracion_propia` | Lo que mide un acelerómetro, con la gravedad incluida. En caída libre es cero | m/s² |
| `cuerpo/<n>/contacto` | Con cuánta fuerza lo aprieta todo lo que toca | N |
| `sensor/<n>` | Un sensor definido en el modelo | La del sensor |
| `musculo/<n>/largo`, `…/velocidad`, `…/fuerza` | Lo que sienten el músculo y su tendón. En un motor, el ángulo y el par | m, m/s, N |
| `medida/<n>/<medida>` | Lo que calcula un [medidor](experimentos.md#medidasnombre) del experimento | La de la medida |
| `motor/<n>` | Orden a un motor o músculo. El único que se escribe | La del motor |

`<n>` es el nombre que tiene en el modelo o, si no tiene, su número de orden. Solo se calculan los canales que usa el archivo de nervios, y leerlos no altera la simulación.

## El ritmo

Los dos programas avanzan **por turnos de la misma duración**, `cada_ms`:

1. El simulador envía lo que siente el cuerpo.
2. El cerebro vive 20 ms y, **a la vez**, el cuerpo se mueve 20 ms con la orden anterior.
3. La respuesta se aplica en el turno siguiente.

Ese turno de retraso equivale a la conducción del nervio, y permite que los dos calculen al mismo tiempo. En el primero de cada intento todavía no hay respuesta, así que los motores quedan en cero.

**Si el cerebro es lento, el cuerpo lo espera.** Nunca sigue con órdenes viejas, y el resultado es el mismo que con un equipo más rápido. El panel indica cuánto se lo espera en cada turno, y se puede pausar o cerrar aunque no conteste.

**Si se corta la conexión**, la simulación queda en pausa con un aviso. **Continuar** vuelve a conectar y repite la pregunta que quedó sin respuesta.

## Guardar, repetir y continuar

| Acción | Qué ocurre |
|---|---|
| **Guardar** | Guarda el cuerpo y las órdenes recibidas. Además le pide al cerebro que se guarde, y el aviso dice con qué nombre o por qué no pudo |
| **Repetir** | Reproduce la sesión desde el principio sin el cerebro, a cualquier velocidad. El resultado es idéntico, bit a bit |
| **Abrir aparte** | Continúa con un cerebro conectado. Para que recuerde lo vivido hay que arrancarlo antes con lo que guardó |
| **Reiniciar** | El cuerpo vuelve al principio y empieza otra grabación. El cerebro sigue: recuerda lo que vivió |
| **Volver aquí** | No está disponible: un cerebro en marcha no puede volver atrás en el tiempo |

En human-brain-little, `--estado sesiones/<nombre>` arranca desde lo guardado.

La grabación ocupa 4 bytes por motor y por turno: con el humanoide, unos 15 MB por hora. Sirve también como control de otro experimento con el mismo tick y la misma cantidad de motores:

```toml
[control]
tipo = "grabacion"
archivo = "../estados/cerebro-externo/minuto.simestado"
```

## Escribir un cerebro propio

[`ejemplos/cerebro_minimo.py`](../ejemplos/cerebro_minimo.py) es un punto de partida completo, en unas 100 líneas. [`cerebro_brazo.py`](../ejemplos/cerebro_brazo.py) parte de él para resolver una tarea. Cualquier programa que responda a estos mensajes sirve: otra red, un control clásico o una persona con un mando.

Es una conexión TCP con un objeto JSON por línea, en UTF-8, y una respuesta por cada pedido. **El cerebro es el servidor y el simulador es el cliente.**

| El simulador envía | El cerebro responde |
|---|---|
| `{"tipo": "hola", "cliente": "simulador"}` | `{"tipo": "manifiesto", "interfaz": "cerebro", "version": 1}` |
| `{"tipo": "paso", "dt_ms": 20, "obs": {…}}` | `{"tipo": "accion", …}` |
| `{"tipo": "guardar", "nombre": "…"}` | `{"tipo": "ok"}` |
| `{"tipo": "adios"}` | `{"tipo": "ok"}` |
| Cualquiera, si no lo entiende | `{"tipo": "error", "mensaje": "…"}` |

- **`obs` y la acción** tienen los campos que defina cada cerebro. El simulador no los interpreta: los llena y los lee según el archivo de nervios. Los que sobran en la respuesta se ignoran.
- **`paso`** significa «vive `dt_ms` con estos sentidos y dime qué mueves».
- **`"empieza": true`** acompaña al `paso` cuando el cuerpo acaba de volver a la postura inicial: al conectarse, al reiniciar y en cada intento. Va fuera de `obs` porque no es algo que se sienta. Se puede ignorar.
- **`guardar`** solo usa letras sin tildes, números, guiones y guiones bajos, hasta 64.
- **Después de un corte** se saluda de nuevo y se repite el último `paso` sin respuesta. El cerebro no debería olvidar nada por una desconexión.
- **Un error** detiene la simulación y muestra su mensaje.

## Problemas frecuentes

| Mensaje | Causa y solución |
|---|---|
| «no se pudo conectar con el cerebro» | No está en marcha, o escucha en otro puerto. Al arrancarlo, pulsar **Continuar** |
| «el cerebro respondió: …» | No aceptó el mensaje. Suele ser un campo mal escrito en `[siente]` |
| «el cerebro no envió «…»» | `[mueve]` pide un campo que no está en la respuesta. El mensaje propone los parecidos |
| «no existe articulacion/…» | El modelo no tiene ese nombre. `--canales` muestra los que hay |
| «cada_ms = … no es múltiplo del tick» | Usar uno de los valores que propone |
| «un cerebro mueve un solo cuerpo» | Poner `mundos = 1` |
| «Esperando al cerebro desde hace…» | Está calculando, o se colgó. Se puede pausar o cerrar sin problema |
| «El cerebro no se guardó» | El estado del cuerpo sí. human-brain-little necesita `--guardar-en` |
| «usa la versión … del protocolo» | El cerebro es más nuevo o más viejo que el simulador. Puede funcionar, sin garantías |

## Límites

| Qué falta | Situación |
|---|---|
| Volver atrás | El protocolo permite guardar un cerebro en marcha, pero no cargarlo |
| Colores | [La vista](#la-vista) es en grises, y tampoco distingue la forma exacta de una malla |
| Tacto en toda la piel | Hoy se siente la fuerza total sobre cada parte del cuerpo, no el punto exacto |
| Un cuerpo con músculos | El [cuerpo humano](../cuerpo-humano/README.md) tiene los 40 de human-brain-little. Uno anatómico, con cientos, queda para la etapa M3 |
| Varios mundos | Haría falta un cerebro por mundo |
| Entrenar con miles de mundos | Es otro camino, directo y sin mensajes. Ver la fase 2 del [plan](plan.md) |
