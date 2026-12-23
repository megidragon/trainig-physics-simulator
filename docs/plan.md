# Plan de acción

**Dónde estamos:** las pruebas P1, P2 y P4 y la fase 1 están terminadas. Además se adelantaron el panel, el visor y los estados guardados, el agua en calma de la fase 4, la arena de la 5 y el viento de la 6. Está en marcha la [fase 2](#fase-2-primeras-criaturas): el péndulo ya aprendió, y faltan las demás criaturas.

Las fases se cierran por **criterio de salida**, no por fecha. Los umbrales numéricos son objetivos iniciales y se ajustan con las mediciones de la fase 0.

## Resumen

| Fase | Resultado | Depende de | Necesita NVIDIA |
|---|---|---|:---:|
| [0. Viabilidad](#fase-0-pruebas-de-viabilidad) | Decisiones D3, D4 y D5 confirmadas o cambiadas | | Solo P3 |
| [1. Núcleo](#fase-1-núcleo) | Mundos en lote, tiempo, guardado, modo sin visor | 0 (P1) | No |
| [2. Primeras criaturas](#fase-2-primeras-criaturas) | Un cuadrúpedo y un humanoide aprenden a caminar | 1 | Recomendable |
| [3. Backend NVIDIA](#fase-3-backend-nvidia) | La misma escena corre en CPU y en CUDA | 1 y P3 | **Sí** |
| [4. Agua](#fase-4-agua) | Un pez aprende a nadar | 2 | No |
| [5. Suelo](#fase-5-suelo) | Una lombriz excava túneles que persisten | 2 | Recomendable |
| [6. Atmósfera](#fase-6-atmósfera) | Viento, turbulencia y lluvia | 2 | No |
| [7. Química](#fase-7-química) | Fuego, y sodio con agua | 4 y 5 | No |
| [8. Ecosistema](#fase-8-ecosistema-y-alta-fidelidad) | Hormiguero, raíces, partículas | 3, 5 y 6 | **Sí** |
| [Módulos y conexiones](#módulos-y-conexiones) | Añadir piezas de otras personas y conectar cerebros externos | 1 | No |

Las fases 4, 5 y 6 son independientes entre sí y se pueden reordenar según interés. La 3 debería cerrarse **antes de la 5**, porque los vóxeles son la primera capa con kernels pesados y conviene diseñarlos con CUDA ya funcionando. Ya hay un equipo con NVIDIA, así que [P3](#p3-capa-base-en-nvidia) se puede hacer cuando convenga. Hasta entonces la fase 3 espera y se avanza con CPU.

## Fase 0. Pruebas de viabilidad

Cada prueba responde una pregunta que podría invalidar el diseño. Solo falta P3.

### P1. MuJoCo por lotes desde Rust

**Aceptada el 2026-12-23.** [Resultados](investigacion/01-motores-rigidos.md#resultado-de-la-prueba-p1). Queda sin hacer la comparación con Rapier.

- Simular 1, 64, 1024 y 4096 copias de un cuadrúpedo y un humanoide en este equipo.
- Aplicar una **fuerza externa distinta en cada mundo**. Es de lo que dependen todas las capas.
- Repetir con Rapier como control.

**Se acepta si** las fuerzas por mundo funcionan, el resultado es idéntico bit a bit con 1 y 16 hilos, y el humanoide supera los 50 mil pasos de física por segundo.

### P2. Un kernel, tres destinos

**Aceptada el 2026-12-23.** [Resultados](investigacion/02-cpu-gpu.md#resultado-de-la-prueba-p2). Se hizo con una RTX 3060. Queda sin probar la GPU Intel.

- Escribir con CubeCL dos kernels representativos: difusión de calor en 3D, y reparto de partículas a grilla sin sumas atómicas en coma flotante.
- Ejecutarlos en CPU y en la GPU Intel vía Vulkan. Comparar con una versión hecha a mano con rayon.

**Se acepta si** los resultados coinciden dentro de tolerancia y la versión de CPU alcanza al menos la mitad del rendimiento de la manual.

### P3. Capa base en NVIDIA

- Correr el mismo humanoide en MuJoCo Warp y en Nexus con 4096 mundos.
- Modificar las fuerzas externas desde un kernel propio **sin pasar por la CPU**.
- Ejecutar los kernels de P2 en CUDA. **Hecho**, junto con P2.

**Se acepta si** al menos un candidato permite compartir memoria. El resultado cierra D4.

Hay un equipo donde hacerla, con una RTX 3060 de 12 GB. Sirve cualquier otro con NVIDIA.

### P4. Puente con Python

- Exponer un entorno mínimo con PyO3 y leer las observaciones sin copia.
- Fijar la versión de Python que soporten PyTorch y las librerías elegidas.

**Se acepta si** el puente consume menos del 5 % del tiempo de un paso con 1024 mundos.

**Hecha, y aceptada para el uso normal.** Leyendo las articulaciones cuesta menos del 5 %. Leer la escena entera en cada tick llega al 11 %, y con cinco ticks por orden vuelve a quedar por debajo. El [resultado](investigacion/03-aprendizaje.md#resultado-de-la-prueba-p4) incluye cómo abaratarlo.

**Salida de la fase:** resultados en `docs/investigacion/` y decisiones actualizadas.

## Fase 1. Núcleo

- Workspace de Rust. Licencia Apache 2.0. [Integración continua](desarrollo.md#integración-continua).
- `sim-core`: mundos en lote, planificador, semillas, guardado y restauración.
- Tiempo: modos ritmo, libre y ticks.
- `sim-rigid` con MuJoCo.
- Interfaz de capas, con el viento constante (V0) como primera capa.
- Ejecutable sin visor, configurado por archivo.
- Panel con visor 3D: experimentos, sesiones simultáneas, velocidad, ticks y estados guardados.

**Criterios de salida**

- [x] Caída libre y plano inclinado coinciden con la solución analítica, y el péndulo doble conserva la energía.
- [x] Una esfera alcanza en el aire la velocidad límite teórica, con menos del 1 % de error.
- [x] Misma semilla, mismo resultado bit a bit, con cualquier cantidad de hilos.
- [x] Guardar, restaurar y continuar equivale a no haber parado.
- [x] La velocidad elegida, las pausas y el visor no cambian la trayectoria.
- [x] Con la capa de viento desactivada, el tiempo por paso no difiere del de un motor sin ella (medido: 0,7 %, margen del 2 %).
- [x] El panel permite iniciar, controlar, guardar y retomar varios experimentos. Probado de punta a punta con clics simulados.

## Fase 2. Primeras criaturas

- `sim-env`: observaciones, acciones, recompensas y reinicio automático por mundo. **Hecho.**
- `sim-py` y un [entrenador PPO](investigacion/03-aprendizaje.md#entrenar-una-red). **Hecho.**
- Entrenamiento visible desde el panel: recompensa por episodio y políticas guardadas.
- Variación de masa y fricción entre mundos. **Hecho.**
- Criaturas, de menor a mayor dificultad: péndulo, saltador, cuadrúpedo, serpiente, humanoide. **Los cuerpos ya están,** y el péndulo aprendió a sostenerse. Faltan los demás.

**Criterios de salida**

- [x] El péndulo se resuelve en CPU en este equipo. Valida todo el circuito.
- [ ] El cuadrúpedo camina hacia una dirección pedida sin caerse durante 20 segundos.
- [ ] La serpiente avanza usando fricción distinta según la dirección.
- [ ] El humanoide camina 10 metros.
- [ ] Las políticas se observan a 0,1x, 1x y por ticks con la misma trayectoria.

El humanoide puede resultar lento de entrenar solo en CPU. Si es así, se usa el modo mixto en un equipo con NVIDIA.

## Fase 3. Backend NVIDIA

- `sim-compute` con CUDA y Vulkan.
- Capa base en el backend elegido en D4.
- DLPack hacia PyTorch.
- Pruebas de paridad entre CPU y GPU.

**Criterios de salida**

- [ ] El backend se cambia con una sola opción de configuración.
- [ ] Las pruebas de paridad pasan en trayectorias cortas.
- [ ] Una política entrenada en GPU mantiene al menos el 90 % de su recompensa en CPU.
- [ ] No hay copias entre CPU y GPU durante un paso, verificado con un perfilador.
- [ ] Con 4096 mundos, NVIDIA supera a la CPU del mismo equipo.

## Fase 4. Agua

- **A0:** fuerzas por parte del cuerpo, flotación propia, densidad y corriente. **Hecho**, con superficie plana y corriente uniforme.
- **A1:** superficie, flotación parcial y corrientes.
- Superficie del agua y corrientes en el visor.

**Criterios de salida**

- [x] Un cuerpo flota a la altura que predice el principio de Arquímedes.
- [x] La velocidad límite de una esfera que se hunde coincide con la teoría.
- [x] Un cuerpo menos denso que el agua no oscila ni gana energía al soltarlo sumergido.
- [ ] Un pez alcanza un objetivo en al menos el 90 % de los intentos. Referencia publicada: 93 %.
- [ ] Se publica cuánto se ahorra entrenando al pez solo con base y agua.

## Fase 5. Suelo

- **S1:** fuerza resistiva, con fuerzas acotadas. **Hecho:** es la capa [`arena`](experimentos.md#capasarena), con sus [resultados y límites](investigacion/04-suelo.md#cómo-se-calcula).
- **S2:** vóxeles dispersos con cohesión, compactación y humedad. Excavar, depositar y desmoronar.
- Visualización de túneles y cortes del terreno.

**Criterios de salida**

- [x] S1 reproduce las curvas publicadas de fuerza según profundidad y ángulo.
- [ ] Un montón de material seco forma un ángulo de reposo realista.
- [ ] La masa total de suelo se conserva al excavar y depositar.
- [ ] Un túnel en suelo cohesivo se mantiene, y en arena seca colapsa.
- [ ] Una lombriz avanza anclándose y deja un túnel.
- [ ] Un topo excava con las patas.

Es la fase con **mayor incertidumbre técnica**. Conviene empezar por el modelo aislado, sin criatura.

## Fase 6. Atmósfera

- **V0:** viento constante. Hecho en la fase 1.
- **V1:** viento según la altura, turbulencia y ráfagas. **Hecho.**
- Clima por mundo: temperatura, humedad, lluvia.
- Lluvia que humedece el suelo y alimenta el agua, si esas capas están activas.

**Criterios de salida**

- [x] El espectro de la turbulencia coincide con el modelo teórico.
- [ ] El cuadrúpedo resiste ráfagas que tiran a la versión entrenada sin viento.
- [ ] La lluvia cambia la estabilidad de un túnel. Requiere la fase 5; si aún no está cerrada, este punto se verifica al cerrarla.

## Fase 7. Química

- Calor con materiales de distinta conductividad.
- Reacciones declaradas en archivos, con validación al cargar.
- Fuego y cambios de fase del agua.

**Criterios de salida**

- [ ] La difusión de calor coincide con la solución analítica en 1D.
- [ ] Masa, átomos y energía se conservan en un recinto cerrado.
- [ ] Una reacción mal balanceada impide cargar el archivo.
- [ ] Sodio en agua produce calor e hidrógeno, y el hidrógeno arde solo si hay oxígeno.
- [ ] El agua apaga un incendio.
- [ ] Los valores termodinámicos tienen fuente primaria, incluido el del NaOH disuelto.

## Fase 8. Ecosistema y alta fidelidad

- Reloj biológico y raíces que buscan humedad.
- Colonia de hormigas como agentes simples sobre vóxeles.
- MPM para agua, arena y barro, con acoplamiento en ambos sentidos.
- Recalibrar los niveles baratos contra MPM.

**Criterios de salida**

- [ ] Una raíz rodea un obstáculo y crece hacia la humedad.
- [ ] Una colonia construye un nido con más de una cámara sin instrucciones explícitas sobre su forma.
- [ ] Un bloque de agua que se derrumba reproduce datos experimentales publicados.

## Módulos y conexiones

Diseño en [Módulos](modulos.md) y [Contratos](modulos-contratos.md). No es una fase más de la cadena: son cinco etapas independientes de la física que se intercalan cuando convenga. Cada una sirve por sí sola. **M1 está completa. A M2 le falta que human-brain-little aprenda a llevar el objeto. M3 está completa.**

| Etapa | Qué se hace | Conviene hacerla |
|---|---|---|
| **M1. Abrir el motor** | Catálogo de capas, controles como contrato, formulario generado. El viento pasa por ahí. No cambia nada a la vista | Primero: abarata todo lo demás |
| **M2. Canales y cerebros** | Articulaciones, sensores y músculos con nombre. Conexión, archivo de nervios y grabación | Junto con la fase 2, que necesita los mismos canales para entrenar |
| **M3. Contenido** | Módulos de cuerpos y experimentos: descripción, importación y combinación de modelos. Mallas y tendones en el visor | Cuando haya un cuerpo anatómico que mirar |
| **M4. Código** | Capas, controles y medidores en WebAssembly, con la ayuda para Rust y una plantilla | Antes de la primera capa de otra persona |
| **M5. Herramientas y vista** | Importadores, generadores, exportadores y dibujos. Lo que ve cada ojo | Al final |

**Criterios de salida**

- [x] M1. Agregar una capa incluida requiere tocar un solo lugar además de su crate, y todos los experimentos y estados anteriores se abren igual. Comprobado bit a bit con los seis experimentos.
- [x] M2. Un cerebro externo mueve un cuerpo durante 60 segundos, y repetir la grabación sin él da el mismo resultado bit a bit. Comprobado con un cerebro de ensayo y con [human-brain-little](investigacion/09-cerebro-real.md).
- [x] M2. Una respuesta lenta del cerebro no cambia el resultado.
- [x] M2. Un cerebro lleva un objeto a su destino usando solo los nervios, y la escena mide que lo logró. Comprobado con un cerebro de ejemplo que no aprende.
- [x] M2. Ese cerebro repite la tarea 100 veces seguidas sin intervención, el simulador cuenta los aciertos, y repetir la sesión da el mismo resultado bit a bit.
- [ ] M2. Llevar el objeto, conectado a human-brain-little.
- [x] M3. Un repositorio con un `modulo.toml` se importa desde el panel y su experimento se inicia sin tocar archivos.
- [x] M3. Una criatura de un módulo y el terreno de otro se simulan en la misma escena.
- [x] M3. Un cuerpo humano con músculos se simula y se ve: el módulo [`cuerpo-humano`](../cuerpo-humano/README.md).
- [ ] M4. La capa de viento como módulo no tarda más de un 10 % que la incluida.
- [ ] M4. Un módulo que se cuelga, agota la memoria o pide acceso a archivos no afecta al simulador.
- [ ] M5. Alguien que no conoce el proyecto crea una capa siguiendo solo la documentación.

## Riesgos

| Riesgo | Impacto | Respuesta |
|---|---|---|
| NVIDIA se prueba tarde | El destino principal queda sin validar, y corregir el diseño cuesta más cuanto más código haya | Mantener la capa base detrás de `RigidBackend` y hacer P3 antes de los vóxeles de la fase 5 |
| Ningún backend NVIDIA permite compartir memoria | Obliga a copiar datos en cada paso | Reconsiderar Newton como base, ver [D1](decisiones.md#d1-rust-como-lenguaje-del-motor) |
| CubeCL cambia o no alcanza | Reescritura de kernels | Versión fija y aislada en `sim-compute`, con alternativa definida en D5 |
| Los vóxeles no permiten aprender a excavar | Se pierde la fase 5 | Probar el modelo aislado primero, y calibrar con MPM |
| Las redes explotan errores de la física | Movimientos imposibles | Fuerzas acotadas, vigilancia de energía y revisión visual periódica |
| Entrenar en CPU es demasiado lento | Ciclos de prueba largos | Criaturas simples aquí, y modo mixto para el humanoide |
| Alcance excesivo | Muchas capas a medias | Una capa por vez. No se abre otra sin cerrar sus criterios |
| El contrato de módulos se fija demasiado pronto | Módulos de otras personas que dejan de funcionar | No publicarlo como estable hasta que lo usen el viento y al menos dos módulos distintos |
| Disco casi lleno en el equipo con Intel (30 GB libres) | Compilaciones que fallan | Un solo perfil de compilación, y lo que más ocupa, en el equipo con NVIDIA |

## Próximos pasos

Para repartir el trabajo entre varias personas o agentes, la lista de [tareas](tareas.md) está ordenada por dependencias.

1. Enseñar a [human-brain-little](investigacion/09-cerebro-real.md) a llevar el cubo con los [intentos repetidos](cerebros.md#una-tarea-llevar-un-cubo), y ver si los aciertos aumentan.
2. Cuadrúpedo caminando con una red en lugar del ritmo fijo actual.
3. La prueba [P3](#p3-capa-base-en-nvidia), que decide cómo llevar la capa base a NVIDIA.
