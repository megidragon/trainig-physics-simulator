# Tareas

Trabajo que cada persona o agente puede tomar por su cuenta, ordenado por lo que depende de qué. El porqué de cada fase y sus criterios completos están en el [plan](plan.md).

- [Cómo tomar una tarea](#cómo-tomar-una-tarea)
- [Reglas para no chocar](#reglas-para-no-chocar)
- [Mapa de dependencias](#mapa-de-dependencias)
- [Nivel 1: se pueden tomar ya](#nivel-1-se-pueden-tomar-ya)
- [Niveles 2 a 6: esperan a otras](#niveles-2-a-6-esperan-a-otras)

**El camino más corto a que un cerebro recoja y mueva un objeto** es [`cerebro-real`](#cerebro-real), y después `entrenar-cubo`.

## Cómo tomar una tarea

1. **Comprobar que está libre.** Cada tarea tiene un código. Si ya existe la rama `tarea/<código>`, alguien la tomó:

   ```bash
   git ls-remote --heads origin 'tarea/*'
   ```

2. **Reservarla** publicando esa rama antes de empezar. Por ejemplo, para `agua`:

   ```bash
   git switch -c tarea/agua && git push -u origin tarea/agua
   ```

   Sin permiso de escritura en el repositorio, se hace desde una copia propia y se reserva con un pull request en borrador, con el código en el título.

3. **Leer** la [guía de desarrollo](desarrollo.md), sobre todo sus [reglas](desarrollo.md#reglas-que-no-se-pueden-romper) y [convenciones](desarrollo.md#convenciones), y el documento que indique la tarea.
4. **Trabajar solo en su terreno**, con commits pequeños.
5. **Entregar** cuando se cumpla lo que dice «Terminada cuando» y pasen las comprobaciones: `cargo fmt`, clippy sin avisos y todas las pruebas. Se abre un pull request que diga qué se midió, qué quedó fuera y qué no se pudo probar.

Una tarea de los niveles 2 a 6 se puede empezar cuando todas las que espera ya están en `main`.

## Reglas para no chocar

**Quien coordina** es quien une las ramas en `main`. Los demás no escriben ahí.

- **Una copia del proyecto por agente.** Dos agentes en la misma carpeta se pisan. Cada copia ocupa varios GB al compilar: conviene tener 10 GB libres.
- **El núcleo no se toca.** `sim-core` es el contrato que usan todos. Si le falta algo, se explica qué y por qué, y lo decide quien coordina.
- **De los archivos compartidos, solo lo indispensable:** la dependencia en los `Cargo.toml`, la línea en `Catalog::builtin` y la sección propia en [Crear experimentos](experimentos.md).
- **Los actualiza quien coordina:** [plan](plan.md), [decisiones](decisiones.md), esta lista, el README y las imágenes.
- **Los experimentos llevan número reservado,** indicado en cada tarea, para que no haya dos iguales.
- **Si choca `Cargo.lock`,** se toma el de `main` y se vuelve a compilar.
- **Las ramas se unen de a una,** cada una puesta al día con `main` y con todas las pruebas en verde.
- **Varios agentes en un mismo equipo comparten su CPU.** El límite es para todos juntos, y pocas compilaciones a la vez van más rápido que muchas.

## Mapa de dependencias

Cada flecha va de lo que hace falta primero a lo que depende de ello. La de `nvidia` a `humanoide` es una ayuda, no una obligación. En color, las que se pueden tomar ya. `ci` y `combinar` no aparecen porque no esperan a ninguna ni condicionan a otra.

```mermaid
graph LR
    cerebro-real --> entrenar-cubo
    python --> entornos
    kernels --> nvidia-prueba --> nvidia
    entornos --> pendulo
    criaturas --> andar
    pendulo --> andar
    pendulo --> nadar
    criaturas --> nadar
    agua --> nadar
    agua --> superficie
    visor --> superficie
    visor --> cuerpo-humano
    modulos-codigo --> herramientas
    suelo --> voxeles
    nvidia --> voxeles
    viento --> clima
    superficie --> clima
    andar --> humanoide
    nvidia -.-> humanoide
    pendulo --> excavar
    voxeles --> excavar
    quimica --> reacciones
    superficie --> reacciones
    voxeles --> reacciones
    excavar --> ecosistema
    clima --> ecosistema
    classDef libre fill:#0f5b66,stroke:#0f5b66,color:#ffffff
    class cerebro-real,python,criaturas,agua,kernels,viento,quimica,suelo,visor,modulos-codigo libre
```

## Nivel 1: se pueden tomar ya

No esperan a nadie y trabajan en carpetas distintas, así que pueden ir todas a la vez. `visor` y `modulos-codigo` comparten el panel: uno trabaja en el dibujo y el otro en los formularios. `visor` y `combinar` comparten `sim-rigid`: conviene avisarse.

| Código | Tarea | Equipo | Abre paso a |
|---|---|---|---|
| [`cerebro-real`](#cerebro-real) | Conectar human-brain-little de verdad | Donde esté ese cerebro. Mejor con NVIDIA | `entrenar-cubo` |
| [`python`](#python) | Controlar el simulador desde Python | Cualquiera | `entornos` |
| [`visor`](#visor) | Dibujar mallas y tendones | Con Vulkan | `cuerpo-humano`, `superficie` |
| [`combinar`](#combinar) | Unir varios modelos en una escena | Cualquiera | |
| [`ci`](#ci) | Pruebas automáticas en GitHub | Cualquiera | |
| [`criaturas`](#criaturas) | Cuerpos nuevos para entrenar | Cualquiera | `andar`, `nadar` |
| [`agua`](#agua) | Capa de agua | Cualquiera | `nadar`, `superficie` |
| [`kernels`](#kernels) | El mismo cálculo en CPU y en GPU | Con una GPU que tenga Vulkan | `nvidia-prueba` |
| [`viento`](#viento) | Turbulencia y ráfagas | Cualquiera | `clima` |
| [`quimica`](#quimica) | Calor y reacciones, aislados | Cualquiera | `reacciones` |
| [`suelo`](#suelo) | Fuerza que opone el suelo granular | Cualquiera | `voxeles` |
| [`modulos-codigo`](#modulos-codigo) | Capas y medidores de otras personas | Cualquiera | `herramientas` |

Están en orden de prioridad para el objetivo actual. Con un solo agente disponible, conviene empezar por arriba.

### `cerebro-real`

Conectar [human-brain-little](cerebros.md#con-human-brain-little) y ajustar la traducción a lo que se observe. Hasta ahora solo se probó con cerebros de ensayo.

- **Terreno:** `nervios/` y un documento nuevo, `docs/investigacion/09-cerebro-real.md`, con lo observado. No se modifica el proyecto del cerebro.
- **Qué mirar:** que acepte cada campo, que no le moleste el aviso `empieza` de cada intento, el signo de cada articulación, cuánto tarda cada turno, y qué hace el brazo en «Llevar un cubo».
- **Terminada cuando** mueve el humanoide y el brazo durante 60 segundos cada uno, y repetir las dos grabaciones sin él da el mismo resultado bit a bit.

### `python`

La prueba [P4](plan.md#p4-puente-con-python): avanzar todos los mundos desde Python y leer lo que sienten sin copiar los datos. Contexto en [Aprendizaje](investigacion/03-aprendizaje.md#interfaz).

- **Terreno:** un crate nuevo, `crates/sim-py`, y `docs/investigacion/03-aprendizaje.md`. Sin recompensas ni reinicios: eso es de `entornos`.
- **Terminada cuando** el puente consume menos del 5 % del tiempo de un paso con 1024 mundos, y el resultado es idéntico al de la consola.

### `visor`

Dibujar mallas y tendones. Hoy se simulan, pero no se ven.

- **Terreno:** el dibujo en `sim-panel` y la lectura del modelo en `sim-rigid`. Hay que ampliar `RigidInfo` y `WorldView`, que son del núcleo: se acuerda antes con quien coordina.
- **Qué cuidar:** mirar no puede cambiar la simulación, y los modelos sin mallas no deben ir más lentos.
- **Terminada cuando** un modelo con mallas y músculos se ve completo.

### `combinar`

Unir en una escena una criatura, el terreno de otra persona y objetos propios, con `[[agrega]]`. El diseño está en [Combinar modelos](modulos.md#combinar-modelos).

- **Terreno:** `sim-rigid`, `sim-lab/src/experiment.rs` y su sección en los documentos de módulos y experimentos.
- **Qué cuidar:** los nombres de cada pieza no chocan entre sí, y un experimento sin `[[agrega]]` da el mismo resultado que hoy, bit a bit.
- **Terminada cuando** el cuerpo de un módulo y el escenario de otro se simulan juntos, y el estado guardado se abre sin ninguno de los dos.

### `ci`

Que GitHub compile y pruebe cada cambio. Es lo que falta para cerrar la fase 1.

- **Terreno:** `.github/`, una sección en `docs/desarrollo.md` y la insignia de estado en el README.
- **Qué cuidar:** las pruebas del panel necesitan Vulkan, que en GitHub se puede dar por software. Dos pruebas miden tiempo real y pueden fallar en un equipo cargado: se corrigen sin aflojar lo que comprueban.
- **Terminada cuando** una ejecución completa pasa con formato, clippy, pruebas y documentación.

### `criaturas`

Los cuerpos que faltan para la [fase 2](plan.md#fase-2-primeras-criaturas): carro con péndulo, saltador, serpiente y pez. Sin red neuronal, movidos con un ritmo fijo.

- **Terreno:** `modelos/` y los experimentos `13` a `16`.
- **Qué cuidar:** la serpiente necesita distinta fricción según la dirección. Un modelo que venga de otro lado conserva su licencia dentro del archivo.
- **Terminada cuando** cada uno aguanta 60 segundos con 16 mundos sin valores inválidos, y pasan las pruebas de reproducibilidad, que los recorren solas.

### `agua`

Flotación, arrastre y corriente, con una superficie plana. Es el comienzo de la [fase 4](plan.md#fase-4-agua), con el modelo elegido en [Agua](investigacion/05-agua.md#a0).

- **Terreno:** un crate nuevo, `crates/sim-water`, `sim-lab/tests/agua.rs`, un modelo, el experimento `09` y `docs/investigacion/05-agua.md`.
- **Qué cuidar:** la flotación sale del volumen sumergido, también a medio hundir. Las fuerzas se acotan, como en el viento.
- **Terminada cuando** un cuerpo flota a la altura que predice Arquímedes, una esfera se hunde a la velocidad teórica, y un cuerpo liviano soltado bajo el agua no gana energía.

### `kernels`

La prueba [P2](plan.md#p2-un-kernel-tres-destinos): escribir una sola vez un cálculo pesado y ejecutarlo en CPU y en GPU. Contexto en [CPU y GPU](investigacion/02-cpu-gpu.md#qué-falta-comprobar).

- **Terreno:** un crate nuevo, `crates/sim-compute`, y `docs/investigacion/02-cpu-gpu.md`.
- **Terminada cuando** los resultados coinciden dentro de una tolerancia declarada, y la versión de CPU alcanza al menos la mitad del rendimiento de una escrita a mano. Un resultado negativo también cierra la tarea: obliga a revisar la decisión [D5](decisiones.md#d5-cubecl-para-los-kernels-propios).

### `viento`

Viento según la altura, turbulencia y ráfagas: el nivel [V1](investigacion/06-atmosfera.md#v1-en-detalle).

- **Terreno:** `crates/sim-air`, `sim-lab/tests/viento.rs`, el experimento `10` y `docs/investigacion/06-atmosfera.md`.
- **Qué cuidar:** el azar sale de `sim_core::rng`. Con los valores de hoy, el resultado tiene que ser idéntico al actual, y los estados guardados tienen que seguir abriéndose.
- **Terminada cuando** el espectro de la turbulencia coincide con el modelo teórico.

### `quimica`

Difusión de calor y reacciones declaradas en archivos, como biblioteca probada por separado, todavía sin panel. Contexto en [Química](investigacion/07-quimica.md).

- **Terreno:** un crate nuevo, `crates/sim-chem`, y `docs/investigacion/07-quimica.md`.
- **Terminada cuando** el calor coincide con la solución analítica en una dimensión, se conservan masa, átomos y energía en un recinto cerrado, una reacción mal balanceada impide cargar el archivo, y cada valor termodinámico cita su fuente primaria.

### `suelo`

La fuerza que opone un suelo granular a lo que se hunde o arrastra en él. Es el nivel S1 de la [fase 5](plan.md#fase-5-suelo), descrito en [Suelo](investigacion/04-suelo.md#fuerza-resistiva-lo-más-barato-que-funciona).

- **Terreno:** un crate nuevo, `crates/sim-soil`, `sim-lab/tests/suelo.rs`, el experimento `12` y `docs/investigacion/04-suelo.md`.
- **Qué cuidar:** no se excava nada todavía. Los túneles son de `voxeles`.
- **Terminada cuando** reproduce las curvas publicadas de fuerza según la profundidad y el ángulo.

### `modulos-codigo`

Capas, controles y medidores de otras personas, en WebAssembly: la etapa [M4](plan.md#módulos-y-conexiones). Importar cuerpos y experimentos ya funciona. El diseño está en los [contratos](modulos-contratos.md#código-por-tick-capas-controles-y-medidores).

- **Terreno:** un crate nuevo, `crates/sim-wasm`, `sim-lab/src/modules.rs`, la ventana de módulos del panel y los dos documentos de módulos.
- **Qué cuidar:** el código de fuera nunca toca archivos ni red, y el resultado no depende de los hilos. Un estado incluye el código que usa.
- **Terminada cuando** se cumplen los criterios de M4.

## Niveles 2 a 6: esperan a otras

El nivel dice cuántos pasos hay por delante. Dentro de cada uno, las tareas son independientes entre sí, salvo que se indique otra cosa.

### Nivel 2

| Código | Tarea | Espera a | Terminada cuando |
|---|---|---|---|
| `entrenar-cubo` | Enseñar al cerebro a llevar el cubo, de lo fácil a lo difícil: acercar la mano, agarrar, llevar | `cerebro-real` | Se publica la curva de aciertos, mejore o no. Nadie sabe todavía si lo aprende |
| `entornos` | `sim-env`: sentidos, órdenes, recompensas y reinicio por mundo. Masa y fricción distintas en cada uno | `python` | Miles de mundos terminan y reinician por separado, y se distingue el fracaso del corte por tiempo |
| `nvidia-prueba` | [P3](plan.md#p3-capa-base-en-nvidia): el humanoide en dos motores de NVIDIA. **Necesita NVIDIA** | `kernels` | Al menos un candidato comparte memoria sin pasar por la CPU, y se cierra la decisión [D4](decisiones.md#d4-backend-nvidia-de-la-capa-base) |
| `cuerpo-humano` | Un cuerpo humano con músculos, importado como módulo | `visor` | Se simula, se ve, y tiene sus nervios escritos |
| `herramientas` | Importadores, exportadores y lo que ve cada ojo, etapa [M5](plan.md#módulos-y-conexiones) | `modulos-codigo` | Alguien que no conoce el proyecto crea una capa siguiendo solo la documentación |
| `superficie` | Superficie del agua con olas y corrientes, y verla en el panel | `agua`, `visor` | Un cuerpo flota sobre una ola, y el panel la dibuja |

### Nivel 3

| Código | Tarea | Espera a | Terminada cuando |
|---|---|---|---|
| `pendulo` | Entrenador en Python, y un péndulo que aprende a equilibrarse | `entornos` | Se resuelve en CPU. Valida todo el circuito de entrenamiento |
| `nvidia` | La [fase 3](plan.md#fase-3-backend-nvidia): la misma escena en CPU y en NVIDIA. **Necesita NVIDIA** | `nvidia-prueba` | Se cumplen los criterios de esa fase |
| `clima` | Temperatura, humedad y lluvia por mundo | `viento`, `superficie` | La lluvia alimenta el agua. Que humedezca el suelo se comprueba después de `voxeles` |

### Nivel 4

| Código | Tarea | Espera a | Terminada cuando |
|---|---|---|---|
| `andar` | El cuadrúpedo camina y la serpiente avanza, con redes entrenadas | `pendulo`, `criaturas` | El cuadrúpedo va hacia donde se le pide 20 segundos sin caerse |
| `nadar` | Un pez aprende a llegar a un objetivo | `pendulo`, `criaturas`, `agua` | Lo alcanza en al menos el 90 % de los intentos |
| `voxeles` | Suelo que se excava, se deposita y se desmorona | `suelo`, `nvidia` | Un túnel en suelo cohesivo se mantiene y en arena seca colapsa, sin perder masa |

### Nivel 5

| Código | Tarea | Espera a | Terminada cuando |
|---|---|---|---|
| `humanoide` | El humanoide aprende a caminar | `andar`. `nvidia` no es imprescindible, pero en CPU puede ser muy lento | Camina 10 metros |
| `excavar` | Una lombriz y un topo aprenden a abrir túneles | `pendulo`, `voxeles` | La lombriz avanza anclándose y deja un túnel |
| `reacciones` | Fuego, cambios de fase, y sodio con agua dentro de una escena | `quimica`, `superficie`, `voxeles` | Se cumplen los criterios de la [fase 7](plan.md#fase-7-química) |

### Nivel 6

| Código | Tarea | Espera a | Terminada cuando |
|---|---|---|---|
| `ecosistema` | Raíces, hormiguero y partículas: la [fase 8](plan.md#fase-8-ecosistema-y-alta-fidelidad). **Necesita NVIDIA** | `excavar`, `clima` | Se cumplen los criterios de esa fase |
