# Viento y clima

**Pregunta:** ¿qué modelo de viento alcanza para entrenar?

**Conclusión:** un viento medio que crece con la altura más una turbulencia estadística. No hace falta simular el aire, salvo para humo, fuego u obstáculos que desvíen el flujo.

## Viento

| Nivel | Modelo | Costo | Habilita |
|---|---|---|---|
| **V0** | Vector constante | Nulo. [Incluido en MuJoCo](https://mujoco.readthedocs.io/en/3.6.0/computation/fluid.html) | Empuje lateral |
| **V1** | Perfil con la altura + turbulencia + ráfagas | Muy bajo | Perturbaciones realistas, equilibrio, vuelo |
| **V2** | Aire en una grilla 3D gruesa | Medio a alto | Humo, fuego, viento que rodea obstáculos |

### V1 en detalle

- **Viento medio:** ley de potencias o logarítmica según la altura. Ambas se usan. Un [trabajo de 2026 con cuadricópteros](https://arxiv.org/abs/2607.01528) combina ley de potencias con turbulencia de von Kármán.
- **Turbulencia:** el modelo de Dryden filtra ruido blanco para que tenga el espectro de una ráfaga real. Cuesta unas pocas operaciones por mundo.
- **Trampa conocida:** los filtros de Dryden dependen de la velocidad respecto del aire. Con el cuerpo quieto y sin viento medio [no producen turbulencia](https://ar5iv.labs.arxiv.org/html/1905.09954). Para criaturas que caminan hay que fijar una velocidad de referencia mínima.
- **Ráfagas:** Dryden es estacionario y no genera golpes de viento aislados. Se agregan como pulsos aleatorios.

La turbulencia se genera a partir de la semilla del mundo, para que cada episodio sea reproducible.

#### Capa de viento variable

El [experimento 10](../../experimentos/10-rafagas.toml) usa las tres pelotas del experimento 04. Cada mundo tiene una fluctuación longitudinal y un pulso comunes a sus cuerpos. La velocidad media sí depende de la altura del centro de cada forma. Para un exponente positivo se multiplica el vector de referencia por `(max(z, 0) / altura)^exponente`. Con exponente cero se usa el vector original incluso a ras del suelo.

La [implementación](../../crates/sim-air/src/weather.rs) usa la componente longitudinal de Dryden. La velocidad de transporte `V` es el módulo del viento de referencia, con un mínimo de 1 m/s. La dirección es la del viento, o +x si está en calma. Es una aproximación para caminantes y objetos lentos. No incluye las componentes transversales ni las diferencias de turbulencia entre puntos del mismo mundo.

Para una escala `L` y una desviación típica `σ`, el filtro de primer orden tiene constante de tiempo `L/V`. Su autocovarianza estacionaria es `σ² exp(−V |t| / L)`. Se muestrea con el paso de física `dt` usando `a = exp(−V dt / L)` y la actualización exacta `u ← a u + σ √(1 − a²) N(0,1)`. El ruido normal se obtiene por Box-Muller con claves de semilla, mundo, tick y componente de `sim_core::rng`.

Cuando no hay un pulso activo, la probabilidad de iniciar uno en un paso es `1 − exp(−frecuencia dt)`. El pulso sigue un coseno elevado desde cero hasta su máximo y de vuelta a cero. Conviene que la duración abarque varios pasos. El estado guarda la fluctuación y los segundos de pulso restantes en 16 bytes por mundo. Reiniciar un mundo borra solo esos dos valores. Con los parámetros originales el estado sigue vacío.

#### Comprobación del espectro

La [prueba de viento](../../crates/sim-lab/tests/viento.rs) infiere la velocidad a partir de la fuerza sobre una esfera quieta. Con aire en calma, `σ = 1 m/s`, `L = 0,2 m` y pasos de 20 ms, descarta los primeros 100 pasos y promedia 1024 periodogramas de 512 muestras. La predicción para cada frecuencia se obtiene transformando la autocovarianza con peso `1 − k/512` para el retardo `k`, porque la ventana es finita.

En ocho frecuencias entre 0,098 y 23,44 Hz, la desviación relativa máxima fue del 4,5 % con semilla 42. La prueba admite un 12 % por frecuencia y comprueba por separado la altura, la forma del pulso y la continuación de un estado. Se reproduce con `cargo test --release --workspace --test viento -- --nocapture`.

## Clima

El clima no se simula como meteorología. Es un **estado global por mundo** que evoluciona lentamente y alimenta a las demás capas:

| Variable | Efecto sobre otras capas |
|---|---|
| Temperatura del aire | Condición de borde para el calor (química) |
| Humedad relativa | Secado del suelo, facilidad de ignición |
| Lluvia | Humedad y cohesión del suelo, nivel de agua, extinción del fuego |
| Radiación solar | Calentamiento, y crecimiento de plantas |

El suelo húmedo es más cohesivo hasta cierto punto y pierde resistencia al saturarse. Esa curva es lo que conecta la lluvia con la estabilidad de un túnel.

Si la capa receptora no está activa, el efecto se ignora. Pedir lluvia sin suelo ni agua es válido.
