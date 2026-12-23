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
