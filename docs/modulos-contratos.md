# Contratos de los módulos

La parte técnica de los [módulos](modulos.md): qué se escribe en cada archivo, qué funciones se intercambian y qué hay que cambiar en el simulador para admitirlos.

> **Diseñado, sin construir.** El contrato de código se probó con un prototipo que no está en el repositorio. [Qué se probó y qué no](investigacion/08-modulos.md#mediciones).

- [Descripción del módulo](#descripción-del-módulo)
- [Código por tick: capas, controles y medidores](#código-por-tick-capas-controles-y-medidores)
- [Código por archivo: herramientas](#código-por-archivo-herramientas)
- [Protocolo con un cerebro externo](#protocolo-con-un-cerebro-externo)
- [Archivo de nervios](#archivo-de-nervios)
- [Cambios en el simulador](#cambios-en-el-simulador)
- [Versiones](#versiones)

## Descripción del módulo

`modulo.toml`, en la raíz. Una clave desconocida es un error, igual que en los experimentos.

### `[modulo]`

| Clave | Si falta | Significado |
|---|---|---|
| `id` | **obligatoria** | `autor/nombre`, en minúsculas sin tildes, números y guiones. No cambia nunca |
| `nombre` | **obligatoria** | El que se muestra |
| `version` | **obligatoria** | `mayor.menor.parche` |
| `licencia` | **obligatoria** | Identificador SPDX, como `Apache-2.0` |
| `descripcion`, `autores`, `pagina` | vacías | Se muestran antes de importar |

`formato = 1`, fuera de la sección, indica la versión de este archivo.

### Piezas

Cada una es una entrada `[[tipo]]`. Todas llevan `id` y `nombre`, y aceptan `descripcion`.

| Tipo | Claves propias |
|---|---|
| `[[modelo]]` | `archivo`, `clase` (`criatura`, `objeto` o `escenario`) |
| `[[experimento]]` | `archivo` |
| `[[nervios]]` | `archivo`, `modelo` (para qué cuerpo sirve) |
| `[[capa]]`, `[[control]]`, `[[medidor]]` | `codigo`, `contrato`, `lee`, y sus parámetros, medidas y dibujos |
| `[[herramienta]]` | `codigo`, `contrato`, `clase` (`importador`, `generador` o `exportador`), `extensiones`, y sus parámetros |

`lee` indica qué datos recibe el código: `cuerpos`, `articulaciones`, `sensores` y `musculos`. Lo que no se pide no se copia, así que conviene pedir lo justo.

### Parámetros, medidas y dibujos

Van debajo de su pieza, como `[[capa.parametro]]`, `[[capa.medida]]` y `[[capa.dibujo]]`.

| Tipo de parámetro | Claves | Valor |
|---|---|---|
| `numero` | `defecto`, `minimo`, `maximo`, `unidad` | Un número, o una lista de largo fijo si `defecto` es una lista |
| `entero` | Las mismas | Un número entero |
| `opcion` | `opciones`, `defecto` | Una de las opciones |
| `interruptor` | `defecto` | `true` o `false` |

`usa` está reservado: un parámetro no puede llamarse así. El simulador valida tipos y límites, y el código recibe solo valores correctos.

| Otros | Claves | Significado |
|---|---|---|
| `medida` | `unidad` | Un número por mundo en cada tick |
| `dibujo` | `forma` (`flechas`, `puntos`, `lineas` o `superficie`), `maximo` | Lo que se pide solo para los mundos visibles |

## Código por tick: capas, controles y medidores

Los tres comparten un contrato y se distinguen por lo que entregan: fuerzas, órdenes a los motores, o solo medidas.

### Un ejemplo completo

La capa del ejemplo de [Módulos](modulos.md#un-módulo-por-dentro), con la ayuda para Rust, `simulador-modulo`:

```rust
use simulador_modulo::*;

/// Columna de aire que sube: más fuerte en el centro, nula en el borde.
struct Columna {
    centro: [f32; 2],
    radio: f32,
    velocidad: f32,
    arrastre: f32,
    movil: Vec<bool>,
    /// Tope para que el arrastre nunca invierta la velocidad en un tick.
    limite: Vec<f32>,
}

impl Capa for Columna {
    fn crear(e: &Escena) -> Result<Self, String> {
        Ok(Self {
            centro: e.parametro("centro"),
            radio: e.numero("radio"),
            velocidad: e.numero("velocidad"),
            arrastre: e.numero("arrastre"),
            movil: e.movil.iter().map(|m| *m != 0).collect(),
            limite: e.masa.iter().map(|m| m / e.dt as f32).collect(),
        })
    }

    fn paso(&mut self, _tick: u64, mundo: Mundo) {
        let mut dentro = 0.0;
        for c in 0..mundo.posicion.len() {
            let [x, y, _] = mundo.posicion[c];
            let distancia = (x - self.centro[0]).hypot(y - self.centro[1]) / self.radio;
            if !self.movil[c] || distancia >= 1.0 {
                continue;
            }
            dentro += 1.0;
            let relativa = self.velocidad * (1.0 - distancia * distancia) - mundo.lineal[c][2];
            mundo.fuerzas[c][2] += relativa * (self.arrastre * relativa.abs()).min(self.limite[c]);
        }
        mundo.medidas[0] = dentro;
    }
}

exportar_capa!(Columna);
```

```bash
cargo build --release --target wasm32-unknown-unknown
```

No hay que escribir cómo guardar, restaurar o reiniciar. Si la capa recuerda algo de cada mundo, usa un elemento por mundo, con `mundo.indice - escena.primer_mundo` como posición.

Se puede usar cualquier lenguaje que compile a WebAssembly, como C o Zig. Lo que sigue es lo que la ayuda de Rust resuelve por dentro.

### Funciones

| El módulo ofrece | Qué hace |
|---|---|
| `memory` | Su memoria |
| `sim_api() → i32` | Versión del contrato: `1` |
| `sim_reservar(bytes: i32) → i32` | Reserva memoria alineada a 16. Se llama solo al crear |
| `sim_crear(cabecera: i32) → i32` | Prepara la pieza. `0` si pudo, otro valor si rechaza la configuración |
| `sim_paso(tick: i64)` | Calcula un tick para todos los mundos del grupo |
| `sim_dibujar(mundo: i32) → i32` | Opcional. Deja los elementos a dibujar y devuelve cuántos son |

| El simulador ofrece | Qué hace |
|---|---|
| `simulador.mensaje(nivel: i32, texto: i32, largo: i32)` | Muestra un texto: `0` información, `1` aviso, `2` motivo de un error |

Un módulo que pida cualquier otra función no se carga.

### Memoria

El simulador reserva los datos una vez y llama a `sim_crear` con la dirección de esta cabecera, de 64 bytes en little-endian. A partir de ahí, en cada tick solo copia números a los mismos lugares.

| Posición | Tipo | Campo |
|---:|---|---|
| 0 | u32 | Mundos de este grupo |
| 4 | u32 | Número del primero |
| 8 | u32 | Cuerpos por mundo |
| 12 | u32 | Formas por mundo |
| 16 | u32 | Motores por mundo |
| 20 | u32 | Entradas de la tabla de datos |
| 24 | u64 | Semilla |
| 32 | f64 | Duración del tick, en segundos |
| 40 | puntero | Masa de cada cuerpo, f32 |
| 44 | puntero | Si cada cuerpo se mueve, u32 |
| 48 | puntero | Formas, 64 bytes cada una |
| 52 | puntero | Parámetros |
| 56 | u32 | Largo de los parámetros, en bytes |
| 60 | puntero | Tabla de datos |

**Formas:** tipo, cuerpo, visible y reservado (u32), y después semiejes (3), centro (3), rotación (4) y reservado (2) en f32. Los tipos son `0` plano, `1` esfera, `2` cápsula, `3` elipsoide, `4` cilindro, `5` caja y `6` otra.

**Parámetros:** uno tras otro y sin relleno: largo del nombre (u32), cantidad de valores (u32), nombre y valores en f64. Las opciones llegan como su número de orden.

**Tabla de datos:** cada entrada son cuatro u32: qué dato es, puntero, cantidad de f32 por mundo y reservado. Los mundos van contiguos.

| Dato | Contenido por mundo | Se pide con |
|---:|---|---|
| 1 a 4 | Posición (3), rotación (4), velocidad (3) y giro (3) de cada cuerpo | `cuerpos` |
| 5 y 6 | Ángulo y velocidad de cada articulación | `articulaciones` |
| 7 | Sensores del modelo, en su orden | `sensores` |
| 8 | Largo, velocidad y fuerza de cada músculo | `musculos` |
| 100 | **Fuerzas:** fuerza (3) y torque (3) sobre cada cuerpo | Todas las capas |
| 101 | **Órdenes** a cada motor | Todos los controles |
| 102 | **Medidas**, en el orden declarado | Quien declare alguna |

Las salidas llegan en cero en cada tick. Las unidades y los ejes son los del [simulador](desarrollo.md#convenciones).

### Reglas

- **Grupos fijos de 32 mundos.** Cada grupo tiene su propia memoria y se calcula en un hilo. El tamaño no depende del equipo, y por eso el resultado tampoco.
- **La memoria es el estado.** Al guardar se copia completa, sin las páginas en cero. Para que sea válido, la única variable global modificable puede ser el puntero de pila, que es lo que generan los compiladores. Si hay otras, el módulo no se carga.
- **Reiniciar** es volver a la copia tomada después de `sim_crear`.
- **El azar** sale de la semilla, el mundo y el tick, con el mismo cálculo que `sim_core::rng`. La ayuda de Rust lo incluye.
- **Instrucciones permitidas:** las estándar y SIMD de 128 bits. No se admiten hilos ni SIMD relajado, que puede variar entre equipos.

## Código por archivo: herramientas

Se ejecutan una vez, fuera de la simulación. Reciben bytes y parámetros, y entregan archivos.

| Clase | Entrada | Salida |
|---|---|---|
| `importador` | Un archivo con una de sus `extensiones` | Un modelo y sus archivos |
| `generador` | Solo parámetros | Un modelo o un experimento |
| `exportador` | Una grabación | Uno o más archivos |

| Función | De quién | Qué hace |
|---|---|---|
| `sim_api`, `sim_reservar` | Módulo | Las mismas de antes |
| `sim_ejecutar(entrada: i32, largo: i32, parametros: i32, largo: i32) → i32` | Módulo | `0` si pudo |
| `simulador.entregar(nombre: i32, largo: i32, datos: i32, largo: i32)` | Simulador | Entrega un archivo. Se puede llamar varias veces |

Los archivos se escriben en la carpeta que elija el usuario. El módulo no sabe cuál es ni puede salir de ella.

**Programas externos.** Para una herramienta en Python o en cualquier otro lenguaje no hace falta un módulo: puede leer las grabaciones exportadas y los [estados](desarrollo.md#formato-de-los-estados), cuyo formato está documentado.

## Protocolo con un cerebro externo

Es el que ya usa [human-brain-little](https://github.com/megidragon/human-brain-little/blob/main/docs/INTERFAZ.md): TCP, un objeto JSON por línea en UTF-8, una respuesta por cada pedido. **El cerebro es el servidor y el simulador es el cliente.**

| El simulador envía | El cerebro responde |
|---|---|
| `{"tipo": "hola", "cliente": "simulador"}` | `{"tipo": "manifiesto", "interfaz": "cerebro", "version": 1, "tic_ms": 20, …}` |
| `{"tipo": "paso", "dt_ms": 20, "obs": {…}}` | `{"tipo": "accion", …}` |
| `{"tipo": "guardar", "nombre": "…"}` | `{"tipo": "ok", …}` |
| `{"tipo": "adios"}` | `{"tipo": "ok"}` |
| Cualquiera, si no lo entiende | `{"tipo": "error", "mensaje": "…"}` |

- **`obs` y la acción** tienen los campos que defina cada cerebro. El simulador no los interpreta: los llena y los lee según el archivo de nervios.
- **Matrices grandes**, como una imagen: `{"b64": "…", "forma": [alto, ancho], "tipo": "u8"}`, con tipo `u8`, `f4` o `f8`.
- **`cada_ms`** tiene que ser múltiplo del tick. Si no lo es, el experimento no se abre y se sugiere un valor.
- **Si se corta la conexión**, la simulación queda en pausa y se puede reconectar. Nunca sigue con órdenes viejas.
- **Sin respuesta**, espera. El panel muestra cuánto tarda cada turno y permite cancelar.

Cualquier programa que responda a estos mensajes sirve como cerebro: otra red, un control clásico o una persona con un mando.

## Archivo de nervios

| Forma | Significado |
|---|---|
| `"destino" = "origen"` | Copia el valor |
| `{ de = "origen", escala = 40 }` | Lo multiplica |
| `{ de = "origen", rango = [0, 2.6], a = [-1, 1] }` | Lleva un rango a otro, sin salirse |
| `{ de = ["uno", "otro"], … }` | Promedia varios orígenes |

En `[siente]` el destino es un campo de `obs` y el origen, un [canal](modulos.md#canales-el-idioma-común). En `[mueve]` es al revés. Como el destino es la clave, no se puede escribir dos veces por error.

## Cambios en el simulador

Hoy cada capa nueva obliga a tocar cuatro lugares, y los controles son una lista cerrada. Esto es lo que hay que abrir:

| Dónde | Hoy | Cambio |
|---|---|---|
| `sim-lab/src/experiment.rs` | `Layers` tiene un campo por capa | Un mapa de nombre a valores, resuelto con un catálogo |
| `sim-core/src/layer.rs` | `step` no puede fallar, y el nombre es fijo al compilar | Devuelve `Result`, y el nombre es un texto |
| `sim-core/src/control.rs` | `Control` es una lista cerrada | Un contrato `Controller`. Los actuales pasan a ser implementaciones |
| `sim-core/src/rigid.rs` | Solo los motores tienen nombre. No se ven articulaciones ni sensores | Nombres para todo, y lectura de canales a pedido |
| `sim-panel/src/form.rs` | Los controles del viento están escritos a mano | Se generan desde la descripción de los parámetros |
| `sim-lab/src/states.rs` | El estado no menciona módulos | Incluye los que usa |

Las interfaces nuevas de `sim-core`:

```rust
/// Un valor que el usuario puede configurar. De aquí salen el formulario y la validación.
pub struct ParamSpec {
    pub id: String,
    pub name: String,
    pub unit: String,
    pub kind: ParamKind,
}

pub enum ParamKind {
    /// Uno o varios números, según el largo de `default`.
    Number { default: Vec<f64>, min: Option<f64>, max: Option<f64>, integer: bool },
    Choice { options: Vec<String>, default: usize },
    Switch { default: bool },
}

/// Valores ya validados, por identificador.
pub type Params = BTreeMap<String, Vec<f64>>;

pub struct LayerSpec {
    pub id: String,
    pub name: String,
    pub params: Vec<ParamSpec>,
    pub measures: Vec<MeasureSpec>,
}

pub struct MeasureSpec {
    pub id: String,
    pub name: String,
    pub unit: String,
}

/// Un tipo de capa disponible: incluido en el simulador o traído por un módulo.
pub trait LayerKind: Send + Sync {
    fn spec(&self) -> &LayerSpec;
    fn build(&self, params: &Params, info: &RigidInfo, seed: u64) -> Result<Box<dyn Layer>>;
}

/// Quién mueve los motores: un ritmo, el azar, un módulo o un cerebro externo.
pub trait Controller: Send {
    /// Canales que necesita leer.
    fn reads(&self) -> &[String];
    /// Cada cuántos ticks decide.
    fn interval(&self) -> u64;
    /// Lee `inputs` y escribe las órdenes: `mundos × motores`.
    fn decide(&mut self, tick: u64, inputs: &[f32], commands: &mut [f32]) -> Result<()>;
    fn save(&self) -> Vec<u8>;
    fn restore(&mut self, state: &[u8]) -> Result<()>;
}
```

`sim-lab` reúne los tipos de capa en un **catálogo**: las incluidas se registran al arrancar, y las de los módulos, al leer su carpeta. El viento pasa por el mismo camino que las demás, así que el mecanismo se prueba solo.

Dos crates nuevos:

| Crate | Responsabilidad |
|---|---|
| `sim-modules` | Leer, comprobar, instalar y buscar módulos. No ejecuta código |
| `sim-wasm` | Ejecutar el código aislado. Es el único que conoce Wasmtime, para poder reemplazarlo |

**Compatibilidad.** Los experimentos actuales se leen igual. Los estados ya guardados también: en ellos, una capa inactiva figura como `null` y se interpreta como ausente.

## Versiones

| Qué | Cómo cambia |
|---|---|
| `formato` del archivo | Sube si se quita o se cambia el sentido de una clave. Agregar una opcional no lo cambia |
| `contrato` del código | Sube si cambian las funciones o la cabecera. Un dato nuevo en la tabla no lo cambia |
| `version` del protocolo de cerebros | La informa el cerebro en su manifiesto. Si no coincide, se avisa antes de empezar |
| `version` del módulo | Mayor si deja de ser compatible con experimentos existentes |

El simulador mantiene los contratos anteriores mientras sea razonable. Si un módulo pide uno más nuevo, el mensaje dice qué versión del simulador hace falta.
