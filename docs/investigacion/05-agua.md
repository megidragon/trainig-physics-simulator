# Agua

**Pregunta:** ¿hace falta simular el fluido para que un pez aprenda a nadar?

**Conclusión:** no para empezar. Un modelo de fuerzas sin fluido explícito predice bien la natación real y es mucho más barato. Las partículas se reservan para salpicaduras, llenado y escenas donde el agua se desplaza.

## La evidencia

| | Modelo de fuerzas ([2602.23283](https://arxiv.org/html/2602.23283)) | Fluido completo ([FishGym](https://ar5iv.labs.arxiv.org/html/2206.01683)) |
|---|---|---|
| Método | Arrastre, sustentación y masa añadida sobre cada parte del cuerpo, en MuJoCo | Lattice Boltzmann de 100×100×100 celdas alrededor del pez |
| Velocidad, un pez | 14,6 veces **más rápido** que el tiempo real, en CPU (i9-11900K) | 3,5 veces **más lento** que el tiempo real, en GPU (Titan Xp) |
| Contraste | Error de 0,019 m/s en velocidad contra un robot real | Error de 0,03 m siguiendo una trayectoria, en simulación |
| Aprendizaje | 93 % de éxito alcanzando objetivos | Converge en unas 6 horas |

Son equipos y años distintos, así que la comparación es de orden de magnitud. Aun así, la distancia es de unas 50 veces por pez.

El modelo simple usa cinco coeficientes ajustados con dos trayectorias reales, y superó a la teoría clásica de cuerpo alargado (0,019 contra 0,134 m/s de error). Su error crece con la frecuencia de aleteo.

[MarineGym](https://arxiv.org/pdf/2503.09203) confirma que el enfoque escala: informa más de 8000 robots submarinos por GPU y 250 mil cuadros por segundo con una hidrodinámica optimizada.

## Qué se pierde sin fluido explícito

El agua no recuerda nada. Un pez no puede aprovechar los remolinos de otro, ni hay estelas, olas propias ni salpicaduras. Para estudiar cardúmenes hidrodinámicos haría falta un nivel superior.

## Niveles

| Nivel | Modelo | Habilita |
|---|---|---|
| **A0** | Fuerzas por parte del cuerpo, más flotación y corriente uniforme | Pez, serpiente acuática, natación sumergida |
| **A1** | Superficie como mapa de alturas, con flotación parcial y corrientes | Nadar en superficie, olas, ríos, charcos por lluvia |
| **A2** | Partículas con acoplamiento en ambos sentidos | Salpicaduras, llenar un túnel, mezclar con tierra |
| **A3** | Fluido completo en un dominio que sigue al cuerpo | Referencia para calibrar A0. Estelas |

### A0

MuJoCo incluye un [modelo de elipsoide](https://mujoco.readthedocs.io/en/3.6.0/computation/fluid.html) con masa añadida, arrastre, sustentación y efecto Magnus, con cinco coeficientes por geometría. La documentación recomienda integradores implícitos al usarlo.

Falta por nuestra cuenta: flotación calculada desde el volumen, y densidad y corriente **que varíen según la posición**. MuJoCo aplica un único valor a todo el espacio, y un cuerpo que entra y sale del agua necesita valores locales.

### A2

Se elige **MLS-MPM** antes que SPH por dos razones:

- **Rendimiento.** En un [caso publicado con WebGPU](https://tympanus.net/codrops/2025/02/26/webgpu-fluid-simulations-high-performance-real-time-rendering/), una misma clase de GPU integrada pasó de unas 30 mil partículas con SPH a unas 100 mil con MLS-MPM en tiempo real. Es una sola fuente, pero en hardware parecido al nuestro.
- **Reutilización.** Es el mismo método del nivel alto de suelo. Una sola implementación sirve para agua, arena y barro.
