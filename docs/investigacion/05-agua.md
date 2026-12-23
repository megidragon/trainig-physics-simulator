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

La capa [`sim-water`](../../crates/sim-water/src/lib.rs) usa una superficie plana. Debajo hay una densidad y una corriente uniformes. Por encima la capa deja de actuar. El [experimento 09](../../experimentos/09-agua.toml) permite comparar tres esferas de distinta densidad en la misma corriente.

#### Fuerzas

- **Flotación.** El empuje vertical es `ρ g Vₛ`, donde `Vₛ` es el volumen sumergido. Actúa en el centro de ese volumen. Si queda a un lado del centro de masa, también hace girar el cuerpo.
- **Arrastre.** En el centro de cada forma se toma la velocidad respecto de la corriente, incluida la rotación del cuerpo. Se usa `½ ρ Cd A v²` en sentido contrario al movimiento relativo. El área es la proyección perpendicular al movimiento multiplicada por la fracción de volumen sumergido. Esa última corrección es una aproximación.
- **Giro.** Lo anterior no ve a una forma que gira sobre su propio centro. Ese giro se frena aparte con `½ ρ Cd P ω²` alrededor de cada eje, donde `P` es la integral de la distancia al cubo sobre el área que avanza. Es exacta en cajas y cilindros, y aproximada en cápsulas y elipsoides. Una esfera, o un cilindro sobre su eje, no mueve agua al girar y no se frena. Se resuelve igual que el arrastre, con la inercia en lugar de la masa.
- **Estabilidad.** Cada forma recibe una parte de la masa del cuerpo proporcional a su volumen. Se limita el exceso de empuje sobre el peso para que, desde el reposo, desplace como máximo un cuarto del espesor medio en un paso. Para el arrastre se toma la raíz positiva de `u + (k dt / m) u² = v`, con `k = ½ ρ Cd A`. La rapidez resultante `u` queda entre cero y la rapidez prevista `v` tras aplicar el peso y el empuje.
- **Cruce de la superficie.** El empuje varía con la profundidad como la fuerza de un resorte. Para amortiguar el ascenso se estima la rigidez a partir del área proyectada verticalmente y se usa la menor de dos masas, la de la forma y la del agua desplazada. Este freno vertical solo actúa en inmersión parcial y se apaga junto con el arrastre.

El [recorte de las formas](../../crates/sim-water/src/immersion.rs) es analítico para esferas y elipsoides. En las cajas se integran 8 × 8 columnas y en los cilindros y cápsulas se integran segmentos de disco por cuadratura. Estos dos métodos aproximan el volumen y el centro de empuje cuando la superficie corta una forma inclinada. Las formas enteramente secas o sumergidas no requieren integración. Se ignoran planos, mallas, relieves, formas auxiliares y cuerpos fijos.

Quedan fuera las olas, las estelas, la sustentación y la masa añadida del fluido. La capa tampoco descuenta los solapamientos entre formas. El fluido global de MuJoCo se debe dejar desactivado para evitar que se aplique dos veces el arrastre.

#### Comprobaciones en CPU

Las [pruebas de agua](../../crates/sim-lab/tests/agua.rs) usan agua de 1000 kg/m³ y gravedad de 9,81 m/s².

```bash
cargo test --release --workspace --test agua
cargo run --release --bin simulador-cli -- experimentos/09-agua.toml --segundos 10
```

- Las cajas de 20 cm de altura y 250, 500 y 750 kg/m³ quedaron sumergidas 5, 10 y 15 cm respectivamente. Se admite un error de 0,1 mm.
- Para una esfera de 10 cm de radio y 1800 kg/m³, con `Cd = 0,47`, el equilibrio entre peso, empuje y arrastre predice 2,11016 m/s hacia abajo. Tras 3 s, con pasos de 2 ms, se midieron 2,11014 m/s. Se admite un error relativo del 0,1 %.
- Al soltar una esfera liviana sumergida, se comprueba la energía en cada paso. A la energía cinética y potencial del cuerpo se suma el trabajo necesario para sumergirlo, la integral del empuje desde que empieza a tocar el agua. Sin este término el ascenso parecería crear energía. Con densidades de 1, 100 y 500 kg/m³ y pasos de 1 y 5 ms, ninguna esfera ganó más de 10⁻⁸ J en un paso. Para 100 kg/m³, el total bajó de 18,49 a 0,31 J en 3 s.
- Una caja, un cilindro, una cápsula y un elipsoide se soltaron inclinados sobre la superficie, con 5, 500 y 900 kg/m³ y pasos de 2 y 5 ms. A los 30 s quedaba como mucho un 1,1 % de la energía cinética inicial. Sin el freno al giro, los de 500 kg/m³ se balanceaban sin parar.
- Una caja que gira sumergida pierde velocidad según `ω₀ / (1 + k ω₀ t / I)`. Se admite un error del 0,2 %.
- Con una corriente horizontal de 0,25 m/s, el flotador debe acercarse a esa velocidad sin superarla en ninguno de los mundos.

### A2

Se elige **MLS-MPM** antes que SPH por dos razones:

- **Rendimiento.** En un [caso publicado con WebGPU](https://tympanus.net/codrops/2025/02/26/webgpu-fluid-simulations-high-performance-real-time-rendering/), una misma clase de GPU integrada pasó de unas 30 mil partículas con SPH a unas 100 mil con MLS-MPM en tiempo real. Es una sola fuente, pero en hardware parecido al nuestro.
- **Reutilización.** Es el mismo método del nivel alto de suelo. Una sola implementación sirve para agua, arena y barro.
