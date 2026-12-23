# El cerebro real, conectado

**Pregunta:** ¿se entienden de verdad el simulador y [human-brain-little](https://github.com/megidragon/human-brain-little)? Hasta ahora todo se había comprobado con un cerebro de ensayo que habla igual.

**Conclusión:** sí, sin cambiar nada en ninguno de los dos. El cerebro acepta todos los campos, mueve cada articulación en el sentido correcto y las sesiones se repiten sin él, bit a bit. Con una tarjeta gráfica va a más del doble del tiempo real. Lo que falta no es la conexión: es que aprenda.

Medido el 2026-12-23 con el cerebro en el commit `d8dff0d` y el simulador en `8f523cd`, en Windows, con un Ryzen 5 5600G y una RTX 3060.

## Cómo repetirlo

En la carpeta del cerebro:

```bash
python -m cerebro.interfaz --escala 0.1 --dispositivo gpu --puerto 8765 --guardar-en sesiones
```

En la del simulador:

```bash
cargo run --release --bin simulador-cli -- experimentos/07-cerebro.toml --segundos 60 --guardar humanoide
```

```bash
cargo run --release --bin simulador-cli -- estados/cerebro-externo/humanoide.simestado --repetir --guardar repetida
```

Y lo mismo con `08-llevar.toml`.

## Resultados

| Qué se comprobó | Humanoide, 60 s | Brazo, 60 s |
|---|---|---|
| Campos aceptados | Todos: articulaciones, cabeza y tacto | Todos: además, el gusto |
| Órdenes que llegan a los motores | 11 de los 21: los demás no tienen músculo que los mueva | 11 de 11 |
| Repetir la grabación sin el cerebro | Cuerpo idéntico, byte a byte | Cuerpo e intentos idénticos, byte a byte |
| Velocidad de la repetición | 277 veces el tiempo real | 131 veces |

**El aviso `"empieza"` no le molesta.** El cerebro lo ignora: el brazo empezó cinco intentos sin que la conversación se resintiera.

**Los sentidos de giro son los correctos.** Con un programa en el lugar del cerebro, se ordenó un par de +0,6 y luego otro de −0,6 a cada articulación, medio segundo cada uno. Las 12 del humanoide y las 4 del brazo doblan con el positivo y extienden con el negativo, y el ángulo que se le cuenta al cerebro sube y baja con ellas.

## Cuánto se lo espera

Un turno son 20 ms simulados.

| Red | Dónde corre | Espera por turno | Velocidad |
|---|---|---:|---:|
| 10 %, 801 409 neuronas | GPU | 7 a 8 ms | 2,2 a 2,4 veces el tiempo real |
| 5 %, 402 034 neuronas | CPU, 4 hilos | 24 a 25 ms | 0,7 a 0,8 veces |

El simulador casi no cuenta: solo, daría esos mismos pasos a más de cien veces el tiempo real.

## Qué hace el cerebro

Se mueve poco y sin propósito, como corresponde a un cerebro que nunca tuvo ese cuerpo:

| | Humanoide | Brazo |
|---|---:|---:|
| Orden media de cada motor | entre −0,01 y +0,02 | entre −0,01 y 0,00 |
| Desviación | 0,04 a 0,07 | 0,03 a 0,04 |
| Turnos con una orden mayor que 0,1 | 5 a 11 % | 3 a 5 % |
| Orden más fuerte | 0,55 | 0,36 |

- **El humanoide empieza tumbado boca arriba y ahí sigue**, con sacudidas. No llega a darse la vuelta.
- **El brazo no lleva el cubo:** 0 de 5 intentos. Que la mano acabe a 5 cm del cubo no es mérito suyo: con todos los motores en cero, el brazo se descuelga y queda a 3,5 cm.

Era lo esperable y no dice nada de si puede aprender. Es el punto de partida, y deja una advertencia: **la distancia de la mano al cubo no sirve para saber si aprende**, porque un brazo inerte la gana. Hay que comparar siempre con el cuerpo sin cerebro.

## Qué falta para poder enseñarle

La conexión alcanza para que el cerebro viva en un cuerpo. Para enseñarle una tarea hace falta más, y es lo que motiva la tarea `cuerpo-humano`:

| Falta | Por qué importa |
|---|---|
| Un cuerpo como el suyo | El cerebro tiene 40 músculos en 20 articulaciones. El humanoide aprovecha 12 y el brazo, 4. Sin manos en el primero ni piernas en el segundo, ninguna tarea los une |
| Músculos en lugar de motores | El cerebro da a cada músculo su fuerza. Un motor solo recibe la resta, y pierde la rigidez de apretar los dos a la vez |
| La carga de cada articulación | Es la señal con la que ese cerebro corrige sus movimientos. Los nervios del humanoide y del brazo no se la dan |
| Un maestro que lleve el cuerpo | Con premio al final, un cerebro que empieza de cero puede no encontrarlo nunca. Aprende de que lo guíen y de notar la diferencia con lo que él hacía |
| La vista | Está prevista en el [plan](../plan.md#módulos-y-conexiones). Sin ella, el objeto solo existe cuando lo toca |
| Exámenes con controles | Que un cuerpo inerte o una grabación de otro intento no puedan aprobar por casualidad |

## Qué no se probó

- **Guardar y reanudar** el cerebro real a mitad de una sesión.
- **Redes mayores** que el 10 %.
- **Linux** con el cerebro real. El protocolo y los nervios son los mismos.
