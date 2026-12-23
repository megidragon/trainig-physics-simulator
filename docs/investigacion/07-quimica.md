# Química

**Pregunta:** ¿cómo se modelan reacciones comunes sin complejidad excesiva y sin violar la conservación?

**Conclusión:** reacciones definidas **como datos** sobre celdas con materiales y temperatura. Cada una se valida al cargarla (átomos y masa balanceados), y el calor liberado sale de tablas termodinámicas.

## Enfoque

Los juegos de "arena que cae" muestran que reglas locales entre celdas vecinas producen fuego, ebullición y corrosión convincentes, y que se [paralelizan bien](https://cis.temple.edu/tagit/publications/TAGIT-TR-18.pdf). Su defecto es que las reglas suelen ser arbitrarias y crean o destruyen materia.

Se toma esa estructura y se le agrega contabilidad: cada celda guarda **moles de cada sustancia** y **energía**, no una etiqueta.

| Nivel | Modelo | Habilita |
|---|---|---|
| **Q0** | Desactivada | |
| **Q1** | Reglas con umbral de temperatura, velocidad efectiva y balance de masa y energía | Ignición, sodio con agua, ácidos y bases, cambios de fase |
| **Q2** | Velocidad según Arrhenius y transporte de gases | Fuego que se ahoga sin oxígeno, propagación realista |

### Calor

Difusión entre celdas vecinas usando la **media armónica** de las conductividades en cada cara, para que un aislante bloquee de verdad. El método explícito es barato pero limita el paso de tiempo según el tamaño de celda, así que lleva subpasos propios.

### Fuego

La ignición necesita combustible, oxígeno y temperatura. La combustión libera calor, que enciende a las celdas vecinas. En gráficos se suele suponer [química infinitamente rápida](https://arxiv.org/pdf/2412.16735), porque la reacción ocurre mucho más rápido que un paso de simulación. Se adopta esa simplificación en Q1.

La madera real no arde directamente: se descompone en gases y carbón. En Q1 se la trata como celulosa que arde al superar un umbral.

## Reacciones iniciales

| Reacción | Ecuación |
|---|---|
| Hidrógeno | 2 H₂ + O₂ → 2 H₂O |
| Metano | CH₄ + 2 O₂ → CO₂ + 2 H₂O |
| Celulosa (madera simplificada) | C₆H₁₀O₅ + 6 O₂ → 6 CO₂ + 5 H₂O |
| Carbón | C + O₂ → CO₂ |
| Magnesio | 2 Mg + O₂ → 2 MgO |
| Sodio con agua | 2 Na + 2 H₂O → 2 NaOH + H₂ |
| Potasio con agua | 2 K + 2 H₂O → 2 KOH + H₂ |
| Calcio con agua | Ca + 2 H₂O → Ca(OH)₂ + H₂ |
| Óxido de hierro (simplificada) | 4 Fe + 3 O₂ → 2 Fe₂O₃ |
| Neutralización | HCl + NaOH → NaCl + H₂O |
| Ácido sobre caliza | CaCO₃ + 2 HCl → CaCl₂ + H₂O + CO₂ |
| Bicarbonato con vinagre | NaHCO₃ + CH₃COOH → CH₃COONa + H₂O + CO₂ |

Más los cambios de fase del agua: congelar, fundir, hervir y condensar.

## Caso de prueba: sodio con agua

Encadena tres efectos, lo que lo hace ideal para validar la capa:

1. El sodio reacciona, libera calor y produce hidrógeno.
2. El calor funde el metal y hierve el agua cercana.
3. Si hay oxígeno y temperatura suficiente, el hidrógeno arde.

**Lo que no va a surgir solo.** Un [estudio de 2015](https://www.nature.com/articles/nchem.2161.pdf) propone que la violencia inicial no se debe al hidrógeno. El metal pierde electrones tan rápido que queda cargado y se fragmenta por repulsión eléctrica, exponiendo superficie nueva. A nuestra escala eso se representa con una **superficie de reacción que crece con la temperatura**, y es un ajuste, no una predicción.

**Energía.** Con los valores de formación encontrados (NaOH sólido, −425,9 kJ/mol; agua líquida, −285,8 kJ/mol) la reacción libera unos 140 kJ por mol de sodio. Con el hidróxido disuelto en agua, que es el caso habitual, el valor es mayor, en torno a 184 kJ/mol. Este último **no se pudo confirmar en una fuente primaria**.

## Datos

Cada sustancia y reacción se declara en un archivo con su fuente. Los valores termodinámicos se toman de [NIST-JANAF](https://janaf.nist.gov/) o equivalentes, nunca de memoria. Las velocidades efectivas se marcan como **ajustadas** cuando no provienen de una medición.

La carga falla si una ecuación no conserva los átomos. Así un error de tipeo no termina creando materia.
