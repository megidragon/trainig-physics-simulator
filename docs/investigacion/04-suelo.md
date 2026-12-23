# Suelo

**Pregunta:** ¿cómo se simula tierra excavable a un costo compatible con el entrenamiento?

**Conclusión:** cuatro niveles de fidelidad. El que habilita lombrices, topos, hormigas y raíces es un **modelo propio de vóxeles con cohesión**. El método de partículas (MPM) queda para NVIDIA y como referencia de calibración.

## Métodos

| Método | Idea | Costo | Recuerda túneles | Límite principal |
|---|---|---|---|---|
| Terreno rígido | Mapa de alturas | Mínimo | No | No se deforma |
| **Fuerza resistiva (3D-RFT)** | Suma la resistencia del suelo sobre cada trozo de superficie del cuerpo | Bajo | No | Solo movimiento lento en material seco |
| **Vóxeles con cohesión** | Celdas con material, compactación y humedad que se quitan o mueven | Medio | **Sí** | Hay que calibrarlo |
| Mapa de alturas + partículas | Suelo en reposo como sólido, granos solo donde se excava | Medio a alto | Parcial | Más complejo de implementar |
| **MPM** | Partículas que intercambian datos con una grilla | Alto | Sí | Pide GPU |
| DEM | Cada grano es un cuerpo | Prohibitivo | Sí | Solo como referencia |

## Fuerza resistiva: lo más barato que funciona

La [3D-RFT](https://ar5iv.labs.arxiv.org/html/2205.14920) divide la superficie del cuerpo en placas y calcula la fuerza según orientación, dirección de avance y profundidad. Se calibra con tres parámetros: densidad, fricción interna y fricción con la superficie.

Es la capa [`sim-soil`](../../crates/sim-soil/src/lib.rs), el nivel S1. El [experimento 12](../../experimentos/12-arena.toml) la muestra: bolas de distinta densidad, placas que caen en distinto ángulo y una bola enterrada que sale a la superficie al arrastrarla. Cómo se usa está en [Crear experimentos](../experimentos.md#capasarena).

Ya se usa para entrenar en paralelo:

- [GM-Loco](https://arxiv.org/html/2609.10286): 4096 humanoides sobre arena en una RTX 4090, a cientos de miles de cuadros por segundo.
- [Cuadrúpedo lunar](https://arxiv.org/html/2606.10273): 1000 mundos en 36 núcleos de CPU. El suelo blando duplicó en promedio el tiempo de entrenamiento por episodio.

Límites declarados por los autores de la ley: régimen cuasiestático, sin cohesión, sin efecto de estela, y profundidad de hasta unas 10 veces el tamaño del cuerpo. El trabajo lunar advierte además que con ángulos pronunciados aparecen fuerzas excesivas que lanzan al robot por el aire. Hay que **acotar las fuerzas**, porque una red aprendería a explotarlas.

### Cómo se calcula

- **Placas.** Cada forma se divide en celdas, 96 en una esfera o en un cubo. Dividir seis veces más fino cambia en promedio menos de un 2,5 % la fuerza sobre un cuerpo hundido.
- **La ley.** Cada placa que avanza recibe una fuerza proporcional a su área y su profundidad. La dirección sale de tres polinomios publicados, con 60 coeficientes. Empuja sin tirar, y roza hasta donde da la fricción.
- **Cuando el suelo puede más.** La ley no depende de la rapidez, así que por sí sola haría temblar a un cuerpo en reposo. Si la fuerza alcanza para detenerlo en el tick, se aplica justo la que lo detiene. Es lo que hace cualquier rozamiento seco, y además es la cota que pedía el trabajo lunar.
- **La carga.** Para detener hay que saber qué empuja, y una capa no ve el peso ni las articulaciones. Se deduce de cuánto cambió la velocidad en el último tick, sin contar lo que hizo el suelo. Por eso la capa recuerda una velocidad por cuerpo, que va en los estados guardados.
- **Al separarse.** La arena no devuelve lo que la hundió: deja de empujar a lo que se aleja.

### Contra lo publicado

El artículo no trae tablas de fuerzas. Se midieron sobre sus figuras, que son vectoriales. Los datos están en las [pruebas](../../crates/sim-lab/tests/suelo.rs), que repiten estas comparaciones.

| Comparación | Contra qué | Diferencia, sobre el mayor valor |
|---|---|---|
| Fuerza según el **ángulo**: esfera, elipsoide y cubo a 27 cm (figura 4) | La ley calculada por sus autores | 1,3 %, 0,9 % y 1,2 % |
| Lo mismo | Su simulación continua de referencia | 7,7 %, 5,0 % y 8,0 %. La de los autores: 7,4 %, 4,8 % y 7,6 % |
| Fuerza según la **profundidad**: cilindro que gira y se hunde 10 cm, a tres velocidades de giro (figura 5) | Su simulación grano por grano | 5 a 9 % en la fuerza, 4 a 8 % en el torque |
| Placa en esferas de vidrio, 35 orientaciones (figura 7) | Mediciones de laboratorio de 2013 | 0,015 N/cm³ sobre 0,24 |

Son diferencias cuadráticas medias. Lo que hay que saber para leerlas:

- **Figura 4.** El artículo da la profundidad inicial, y la fuerza se mide después de avanzar sin decir cuánto. Suponemos 3 cm, un único valor que explica las tres formas y todos los ángulos. Sin él, la diferencia con la ley de los autores llega al 10 %. En el cubo se deja fuera el ángulo de 0°, donde dos caras se deslizan de canto y la ley da un salto.
- **Figura 5.** La fuerza crece con la profundidad entre un 8 y un 19 % más rápido que en la simulación de granos, según el giro.
- **Figura 7.** Se ajusta un solo número, la resistencia, como indica el método. Da 0,26 N/cm³, lo que corresponde a una fricción interna de 0,32. No se comparan las siete orientaciones de canto.

### Lo que hace en una escena

| Qué | Resultado |
|---|---|
| Bola de acero de 5 cm de radio que cae medio metro | Se hunde lo que predice el balance de energía, con menos de 0,2 mm de diferencia entre 1 y 4 ms por tick |
| Veinte segundos en reposo | Se mueve menos de 0,01 mm |
| Bola de 2 kg arrastrada en horizontal a 30 cm de profundidad | Sube con 17°. Según la figura 4, la fuerza vertical se anula entre 15 y 30° |
| 256 cadenas de cuatro piezas que caen girando | Entre una caída y el reposo, ninguna gana más de 0,005 J en total. Todas se detienen |
| Cuadrúpedo con su trote fijo, 128 mundos, 10 s | Con 3 cm de arena sobre el piso avanza a 0,95 m/s, igual que sin arena, y no se cae ninguno. Con 6 cm baja a 0,58 m/s y se caen 61. En arena profunda se caen 114: ese ritmo no sirve, hay que aprender otro |

**Costo:** entre 4 y 8 µs por mundo y tick en una máquina virtual de 4 hilos. El motor solo tarda allí 2 µs con el cuadrúpedo y 4 con el humanoide, así que un tick con arena tarda entre 2,5 y 4 veces lo que uno sin ella.

### Límites

- **Material seco y movimiento lento.** El límite lo dan los autores. No hay cohesión, ni estela, ni pendientes: la superficie es horizontal.
- **Los cuerpos no se tapan entre sí.** Cada parte siente el suelo como si estuviera sola. Donde dos formas se tocan se cuenta de más.
- **Un pie liviano con mucha carga se apoya sobre algo elástico.** La fuerza usa la masa de cada cuerpo suelto, que es el lado seguro. Un pie de 100 g que sostiene 20 kg se hunde entre 16 y 23 cm según el tick, de 0,5 a 10 ms. No rebota, pero no es exacto. Para corregirlo hace falta que el núcleo entregue a las capas la inercia efectiva de cada cuerpo, que MuJoCo ya calcula (`body_invweight0`).
- **La inercia se deduce de las formas visibles,** porque tampoco llega a las capas.
- **Las mallas no reciben fuerza,** igual que con el viento y el agua.

**Sirve para** caminar sobre arena o tierra suelta. **No sirve para** excavar: el modelo no guarda ningún estado del suelo.

## Vóxeles: el nivel que hay que construir

No se encontró un simulador abierto que combine túneles persistentes, cuerpos articulados y miles de mundos. Es la parte más original del proyecto y la de mayor riesgo.

Tres hallazgos simplifican el problema:

1. **Las paredes de un túnel están poco cargadas.** Con tomografías de hormigas excavando, un [estudio en PNAS](https://authors.library.caltech.edu/records/nm7th-hgm94) mostró que el suelo forma arcos que descargan la zona cercana al túnel. De ahí inferimos que una regla local de estabilidad (cohesión, humedad y tamaño del hueco) puede bastar, sin resolver las tensiones de todo el volumen. Es una inferencia nuestra que hay que probar.
2. **Una lombriz avanza anclándose.** Expande una parte del cuerpo contra las paredes y empuja con el resto, según una [revisión sobre excavación en animales blandos](https://www.frontiersin.org/journals/robotics-and-ai/articles/10.3389/frobt.2023.1057876/full). El modelo necesita presión radial y fricción que dependa de la dirección.
3. **El suelo alrededor puede ser un conjunto de resortes.** Una [tesis sobre un robot lombriz](https://etd.auburn.edu/handle/10415/10361) lo modela como masas y resortes independientes para captar compresión y rebote. Es barato y se paraleliza bien.

Estado propuesto por celda: material, fracción sólida, compactación, humedad y temperatura. Con almacenamiento **disperso por bloques**, el subsuelo intacto no ocupa memoria.

## Enfoque híbrido para excavación

[Servin y colaboradores](https://arxiv.org/abs/2011.00459) (2021) tratan el suelo en reposo como sólido y activan partículas solo en la zona removida. Informan más de mil veces la velocidad de la referencia, con diferencias de hasta 10 a 25 % en resistencia y desplazamiento. La lección se aplica a nuestros vóxeles: **calcular solo cerca de donde algo se mueve**.

## MPM

- [Newton](https://github.com/newton-physics/newton) ofrece un MPM implícito para arena, nieve y materiales viscosos, y puede acoplarlo con robots. Tanto el solver como el acoplamiento figuran como experimentales.
- [Nexus](https://dimforge.com/blog/2026/10/25/dimforge-Q3-technical-report) tiene un MPM explícito con grilla dispersa, pero solo en un sentido: el cuerpo empuja al suelo y el suelo no empuja al cuerpo. Eso **no sirve para aprender a excavar** hasta que incorpore el acoplamiento en ambos sentidos, que tiene anunciado.

Uso previsto: calibrar los vóxeles y la fuerza resistiva, y escenas donde el flujo del material importe.

## Raíces y hormigas

Son problemas de otra escala de tiempo:

- **Raíces.** Crecen en días, no en milisegundos. Modelos como [OpenSimRoot](https://pmc.ncbi.nlm.nih.gov/articles/PMC5575537) simulan arquitectura de raíces y absorción de agua. En el motor, la raíz crece por la punta y elige dirección según resistencia y humedad de los vóxeles. Requiere un **reloj biológico propio**, separado del físico.
- **Hormigas.** Resolver los contactos de miles de patas no aporta al objetivo. Cada hormiga es un agente simple que quita, carga y deposita celdas. Una hormiga articulada completa es un experimento aparte.
