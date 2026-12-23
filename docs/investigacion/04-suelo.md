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

Ya se usa para entrenar en paralelo:

- [GM-Loco](https://arxiv.org/html/2609.10286): 4096 humanoides sobre arena en una RTX 4090, a cientos de miles de cuadros por segundo.
- [Cuadrúpedo lunar](https://arxiv.org/html/2606.10273): 1000 mundos en 36 núcleos de CPU. El suelo blando duplicó en promedio el tiempo de entrenamiento por episodio.

Límites declarados por sus autores: régimen cuasiestático, sin cohesión, sin efecto de estela, y profundidad de hasta unas 10 veces el tamaño del cuerpo. El trabajo lunar advierte además que con ángulos pronunciados aparecen fuerzas excesivas que lanzan al robot por el aire. Hay que **acotar las fuerzas**, porque una red aprendería a explotarlas.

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
