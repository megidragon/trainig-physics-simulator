# Cuerpo humano

Una persona de 1,74 m y 70 kg con 40 músculos, manos que agarran, piel, oído interno y dos ojos. Es el cuerpo con el que aprende [human-brain-little](https://github.com/megidragon/human-brain-little): siente y mueve lo que ese cerebro conoce, con sus mismos nombres.

![Las tres escenas: sentado con alguien que le ofrece una cosa, ante la mesa y de pie con un andador](imagenes/escenas.webp)

Es un [módulo](../docs/modulos.md) del simulador y no contiene código: solo cuerpos, nervios y experimentos.

## Usarlo

1. Instalarlo, desde la carpeta del simulador:

   ```bash
   cargo run --release --bin simulador-cli -- modulo instalar cuerpo-humano
   ```

   En el panel se hace con **Módulos…**, y desde otro equipo, con la dirección de esta carpeta en GitHub.

2. Poner en marcha el cerebro, desde la carpeta de human-brain-little:

   ```bash
   python -m cerebro.interfaz --escala 0.1 --puerto 8765 --dispositivo gpu --guardar-en sesiones
   ```

   Sin tarjeta NVIDIA, se quita `--dispositivo gpu`.

3. En el panel, elegir «Sentado» y pulsar **Iniciar simulación**.

También se puede probar sin instalarlo y sin ventana:

```bash
cargo run --release --bin simulador-cli -- cuerpo-humano/experimentos/sentado.toml --segundos 60 --guardar primera
```

## Experimentos

| Experimento | Qué hay | Qué se mide |
|---|---|---|
| Sentado | Una silla con correa, y alguien que le ofrece un palito | Cabeza y tronco derechos, hacia dónde mira, y si alcanza, sostiene o lleva a la boca lo ofrecido |
| Mover un cubo | Una mesa, un cubo y una bandeja | Si el cubo acaba en la bandeja, quieto y suelto. Se repite solo |
| Comer de la mesa | Lo mismo | Si el cubo llega a la boca. Se repite solo |
| De pie | El cuerpo suelto, con un andador que lleva parte del peso | Altura e inclinación |
| Ir hasta la meta | Lo mismo, y una meta que cambia de lugar | Si llega. Se repite solo |
| Buscar la meta | Lo mismo, con la meta detrás | Si se da la vuelta y llega. Se repite solo |
| Acostado | Una colchoneta | Altura e inclinación |

Cada uno tiene además su versión [con maestro](#con-maestro).

**Qué esperar.** Un cerebro que todavía no aprendió nada no se sostiene: se le cae la cabeza, y de pie dobla las rodillas hasta colgar del andador. Es lo normal en un recién nacido, y el punto de partida para enseñarle.

## Qué siente y qué mueve

| Siente | Detalle |
|---|---|
| Articulaciones | Ángulo y velocidad de las 20 del cerebro, de −1 (extendida) a 1 (flexionada) |
| Piel | 25 zonas: talón, planta y dedos de los pies, piernas, espalda, brazos, palma, dedos, pulgar y cara |
| Oído interno | Giro y aceleración de la cabeza |
| Ojos | Dos, en grises. 210° × 160° con 70 × 53 puntos, y el cerebro recorta de ahí hacia dónde mira |

| Mueve | Detalle |
|---|---|
| Músculos | 40: un flexor y un extensor por articulación. Solo tiran, y hacen menos fuerza cuanto más cortos están o más rápido se acortan |
| Cabeza | Girar y ladear, con una orden para cada cosa |
| Mandíbula | Cuánto se abre, hasta 28° |

La mano tiene tres dedos y pulgar. Un solo tendón los cierra a la vez, y cada dedo se detiene donde encuentra algo, así que se adapta a la forma de lo que agarra.

Lo que no es del cuerpo, como la digestión, el cansancio o el sueño, lo simula el propio cerebro.

## Con maestro

En los experimentos «con maestro», otro programa puede llevar el cuerpo con la fuerza que quiera, desde guiarlo por completo hasta soltarlo. Los usa el entrenador de human-brain-little. Para ver una lección, se pone en marcha en la carpeta de ese proyecto, y luego se inicia aquí el experimento que diga:

```bash
python -m entrenamiento.fisica mostrar comer
```

![El maestro le lleva la mano hasta el cubo, lo agarra y se lo acerca a la boca](imagenes/comer.webp)

El maestro tiene sus propios canales, dentro de `maestro`. **No son para el alumno:** quien entrena los aparta antes de pasarle los sentidos.

| Recibe | Qué es |
|---|---|
| `maestro.q.*`, `maestro.v.*` | Ángulo y velocidad de cada giro, en radianes |
| `maestro.par.*` | La fuerza que está haciendo el maestro: lo que al alumno le falta o le sobra |
| `maestro.lugar.*`, `maestro.giro.*` | Dónde están las partes del cuerpo y las cosas |
| `maestro.medidas.*` | Lo que dicen los medidores |

| Ordena | Qué es |
|---|---|
| `maestro.guia.*`, `maestro.freno.*` | Lleva un giro como un muelle con freno: `par = fuerza · (rigidez · (deseado − real) − freno · rapidez)`. A `guia` se le da `fuerza · deseado`, y a `freno`, la fuerza, de 0 a 1 |
| `maestro.motores.*` | Lo demás de cada escena: la mano que ofrece cosas, o cuánto sostiene el andador |

## Cambiarlo

Los modelos, los nervios y los experimentos los escribe un programa de Python, sin nada que instalar:

```bash
cd cuerpo-humano && python3 generar.py
```

| Archivo | Qué contiene |
|---|---|
| `cuerpo.py` | Medidas, articulaciones, músculos, manos, andador y la mano que ofrece cosas |
| `nervios.py` | Qué canal es cada sentido y qué músculo mueve cada orden |
| `generar.py` | Escenas, medidas y experimentos |

**Para añadir una escena**, en `generar.py`:

1. Escribir una función como `en_la_mesa`, que ponga los objetos y guarde la postura inicial, y llamarla al final del archivo.
2. Decir qué mide en `MEDIDAS`, y qué ve el maestro en `CUERPOS` y `GIRAN`.
3. Añadir sus nervios sin maestro a `SOLO`, y los motores que maneja el maestro a `MOVIBLES`.
4. Añadir la fila del experimento a `EXPERIMENTOS`, y sus piezas a `modulo.toml`.
5. Ejecutar `generar.py` y comprobarlo:

   ```bash
   cargo run --release --bin simulador-cli -- modulo comprobar cuerpo-humano
   ```

## Qué está simplificado

- **Cada brazo se mueve en un solo plano,** con el codo metido hacia dentro para que la mano llegue a la boca. Son los tres giros que tiene el cerebro: no alcanza lo que está a los costados.
- **La cadera solo dobla hacia delante y hacia atrás.** Para cambiar de rumbo hace falta el andador, que gira hacia donde se vuelve la cabeza.
- **Los pesos y las fuerzas son aproximados,** los de una persona media, y no salen de un estudio concreto, salvo la de inclinar el tronco de lado (McNeill y otros, 1980). Alcanzan para que se mueva como una persona, y no para sacar conclusiones de anatomía.
- **El tacto es la fuerza total sobre cada zona,** no el punto exacto.
- **La piel no nota la temperatura,** y los ojos no ven colores.

## Licencia

[Apache 2.0](LICENSE), como el simulador. El cuerpo está escrito desde cero y no incluye modelos de otras personas.
