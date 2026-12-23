"""Escribe los modelos, los nervios y los experimentos de este módulo.

    python3 generar.py

Solo necesita Python 3. Los archivos que escribe se guardan en Git, así que para usar el módulo no
hace falta ejecutarlo: solo para cambiarlo.
"""

from pathlib import Path

import nervios
from cuerpo import (
    CADERA_ALTO, MANO_LISTA, actuadores, andador, base, cuerpo, en_los_dos, escribir, marca, n, nodo,
    postura, presentador, tacto, tendones,
)

AQUI = Path(__file__).parent

# Sentado: la cadera a esta altura deja los pies planos en el suelo.
ASIENTO = 0.53
MESA_ALTO = 0.64
CAMA = 4.2  # a cuántos metros por detrás está la colchoneta
SENTADO = {**en_los_dos(cadera=83.5, rodilla=83.5, hombro=2, codo=97, muneca=5), **MANO_LISTA}
# Lo que la mano derecha alcanza por encima de la mesa va en una curva, no en una recta, y llega
# girada hacia dentro: lo que tiene que agarrar está girado igual.
CERCA, LEJOS = (0.34, 0.0), (0.47, -0.040)
GIRO_MANO = 40
TELA = "0.45 0.50 0.52 1"
ROJO, AZUL, NARANJA = "0.80 0.35 0.18 1", "0.10 0.42 0.45 1", "0.85 0.50 0.15 1"


def con_cuerpo(nombre, lugar, libre):
    modelo = base(nombre)
    cuerpo(modelo.find("worldbody"), lugar, libre)
    tendones(modelo)
    actuadores(modelo)
    tacto(modelo)
    return modelo


def silla(mundo, x=0.0, y=0.0):
    silla = nodo(mundo, "body", name="silla", pos=n(x, y, ASIENTO - 0.095))
    caja = dict(class_="mueble", rgba=TELA)
    nodo(silla, "geom", pos="0.01 0 -0.02", size="0.21 0.16 0.02", **caja)
    nodo(silla, "geom", pos="-0.145 0 0.28", size="0.015 0.18 0.22", **caja)
    nodo(silla, "geom", pos=n(-0.05, 0, -0.2375), size=n(0.03, 0.03, 0.1975), **caja)


def mesa(mundo):
    mesa = nodo(mundo, "body", name="mesa", pos=n(0.45, 0, MESA_ALTO - 0.01))
    nodo(mesa, "geom", size="0.31 0.5 0.01", class_="mueble")
    for y in (0.47, -0.47):
        nodo(mesa, "geom", pos=n(0, y, -0.32), size=n(0.27, 0.015, 0.31), class_="mueble")


def bandeja(mundo, nombre, lugar, color=AZUL, alto=0.04):
    """Algo más alta que la mesa, para que nada llegue empujándolo. Su `destino` es donde queda el
    centro de lo que se deja."""
    bandeja = nodo(
        mundo, "body", name=nombre, pos=n(*lugar, MESA_ALTO + alto / 2), euler=n(0, 0, GIRO_MANO),
    )
    nodo(bandeja, "geom", size=n(0.05, 0.06, alto / 2), class_="mueble", rgba=color)
    marca(bandeja, "destino", n(0, 0, alto / 2 + 0.025))


def sentado():
    """Con las manos libres y alguien que le ofrece una cosa: mirar, tocar, agarrar, llevar a la boca."""
    modelo = con_cuerpo("sentado", (0, 0, ASIENTO), libre=False)
    mundo = modelo.find("worldbody")
    silla(mundo)
    lugar, masa = (0.40, 0.0, 1.05), 0.08
    cosa = nodo(mundo, "body", name="cosa", pos=n(*lugar), euler=n(0, 0, GIRO_MANO))
    nodo(cosa, "freejoint", name="cosa")
    # Un palito de pan, o un sonajero: cruza la palma y asoma por los lados.
    forma = dict(condim="4", friction="1.2 0.02 0.001", rgba=NARANJA)
    nodo(cosa, "geom", type="capsule", fromto="0 -0.05 0 0 0.05 0", size="0.016", mass=masa, **forma)
    nodo(cosa, "site", name="cosa")
    presentador(modelo, "cosa", masa, lugar, GIRO_MANO)
    postura(modelo, "sentado", SENTADO)
    escribir(modelo, AQUI / "modelos" / "sentado.xml", "Sentado, con alguien que le ofrece una cosa.")


def en_la_mesa():
    """Un cubo y una bandeja donde dejarlo."""
    modelo = con_cuerpo("mesa", (0, 0, ASIENTO), libre=False)
    mundo = modelo.find("worldbody")
    silla(mundo)
    mesa(mundo)
    bandeja(mundo, "bandeja", LEJOS)
    cubo = nodo(mundo, "body", name="cubo", pos=n(*CERCA, MESA_ALTO + 0.025), euler=n(0, 0, GIRO_MANO))
    nodo(cubo, "freejoint", name="cubo")
    nodo(
        cubo, "geom", type="box", size="0.025 0.03 0.025", mass="0.15", condim="4",
        friction="1.2 0.02 0.001", rgba=ROJO,
    )
    # La mano derecha empieza por encima de la mesa y más acá del cubo. El brazo izquierdo cuelga a
    # un lado: encima de la mesa estorba al otro.
    listo = dict(hombro_D=4, codo_D=118, muneca_D=40, hombro_I=-8, codo_I=5)
    postura(modelo, "sentado", {**SENTADO, **listo})
    escribir(modelo, AQUI / "modelos" / "mesa.xml", "Sentado ante una mesa, con un cubo y una bandeja.")


def habitacion():
    """El cuerpo suelto, con un andador, una meta a la que llegar y una colchoneta."""
    modelo = con_cuerpo("habitacion", (0, 0, CADERA_ALTO), libre=True)
    mundo = modelo.find("worldbody")
    andador(modelo, (0, 0, CADERA_ALTO))
    meta = nodo(mundo, "body", name="meta", pos="2.5 0 0")
    nodo(meta, "freejoint", name="meta")
    nodo(meta, "geom", type="cylinder", pos="0 0 0.02", size="0.18 0.02", mass="8", rgba=TELA)
    nodo(meta, "geom", type="cylinder", pos="0 0 0.65", size="0.03 0.61", mass="1", rgba=TELA)
    nodo(meta, "geom", type="sphere", pos="0 0 1.33", size="0.09", mass="0.2", rgba=NARANJA)
    # Lejos: quien empieza de espaldas a la meta necesita sitio para darse la vuelta.
    cama = nodo(mundo, "body", name="colchoneta", pos=f"{-CAMA} 0 0.06")
    nodo(cama, "geom", size="1.0 0.45 0.06", class_="mueble", rgba=AZUL, solref="0.03 1")
    listo = {**en_los_dos(cadera=8, rodilla=12, tobillo=4, codo=15), **MANO_LISTA}
    derecho = [0, 0, CADERA_ALTO - 0.006, 1, 0, 0, 0]
    # La meta, delante, detrás, o muy lejos para poder caminar sin tropezar con ella.
    postura(modelo, "ante_la_meta", listo, {"cuerpo": derecho})
    postura(modelo, "de_espaldas", {**listo, "andador_giro": 180}, {"cuerpo": [*derecho[:3], 0, 0, 0, 1]})
    postura(modelo, "de_pie", listo, {"cuerpo": derecho, "meta": [60, 0, 0, 1, 0, 0, 0]})
    boca_arriba = [0.25 - CAMA, 0, 0.12 + 0.11, 0.5**0.5, 0, -(0.5**0.5), 0]
    postura(modelo, "acostado", {**en_los_dos(cadera=8, rodilla=10, codo=20), **MANO_LISTA}, {"cuerpo": boca_arriba})
    escribir(modelo, AQUI / "modelos" / "habitacion.xml", "Suelto en una habitación, con un andador.")


# Lo que mueve cada escena además del cuerpo. Sin maestro, queda fijo en estos valores.
OFRECE = {"iman_x": 1, "iman_y": 1, "iman_z": 1, "iman_giro_x": 1, "iman_giro_y": 1, "iman_giro_z": 1}
SUJETO = {"freno_tronco": 1, "freno_tronco_lado": 1}
COLGADO = {
    "arnes_alto": 0.8, "arnes_adelante": 1, "arnes_lado": 1, "arnes_ladeo": 1, "arnes_cabeceo": 1,
    "arnes_giro": 1, "ruedas": 1,
}
MOVIBLES = {
    "sentado": [*OFRECE, "ofrece_x", "ofrece_y", "ofrece_z", "ofrece_giro"],
    "mesa": [],
    "habitacion": [*COLGADO, "empuje", "timon"],
}
# Los nervios sin maestro: en qué escena, cómo está el cuerpo, y qué lo sostiene. El andador va hacia
# donde se gira la cabeza, porque la cadera de este cuerpo no sabe cambiar de rumbo.
SOLO = {
    "sentado": ("sentado", "sentado", OFRECE | SUJETO, {}),
    "mesa": ("mesa", "sentado", SUJETO, {}),
    "habitacion": ("habitacion", "de_pie", COLGADO, {"motor/timon": {"de": "cabeza.giro", "escala": -1}}),
    "acostado": ("habitacion", "tumbado", {}, {}),
}

MANOS = ["agarre_I", "agarre_D"]
CUERPOS = {
    "sentado": ["cosa", *MANOS, "boca", "cabeza"],
    "mesa": ["cubo", "destino", *MANOS, "boca", "cabeza"],
    "habitacion": ["pelvis", "torax", "cabeza", "boca", "meta", "andador", "pie_I", "pie_D"],
}
GIRAN = {
    "sentado": ["cosa", "cabeza"], "mesa": ["cubo", "cabeza"], "habitacion": ["pelvis", "torax", "cabeza", "andador"],
}

# Lo que mide cada escena. Todos sus experimentos miden lo mismo, y cambia cuál termina el intento.
MEDIDAS = {
    "sentado": {
        "cabeza": dict(usa="erguido", cuerpo="cabeza", inclinacion=20),
        "tronco": dict(usa="erguido", cuerpo="torax", inclinacion=15),
        "mirar": dict(usa="mirar", cuerpo="cabeza", objeto="cosa", margen=15),
        "mano-i": dict(usa="llegar", cuerpo="agarre_I", destino="cosa", radio=0.04),
        "mano-d": dict(usa="llegar", cuerpo="agarre_D", destino="cosa", radio=0.04),
        "sostener": dict(usa="sostener", objeto="cosa", mano="agarre_D", altura=0.72, radio=0.05),
        "boca": dict(usa="llegar", cuerpo="cosa", destino="boca", radio=0.05),
    },
    "mesa": {
        "tarea": dict(usa="llevar", objeto="cubo", destino="destino", mano="agarre_D"),
        "mano-d": dict(usa="llegar", cuerpo="agarre_D", destino="cubo", radio=0.04),
        "sostener": dict(usa="sostener", objeto="cubo", mano="agarre_D", altura=0.70, radio=0.05),
        "boca": dict(usa="llegar", cuerpo="cubo", destino="boca", radio=0.055),
        "cabeza": dict(usa="erguido", cuerpo="cabeza", inclinacion=45),
    },
    "habitacion": {
        "de-pie": dict(usa="erguido", cuerpo="torax", altura=1.1, inclinacion=25),
        "cabeza": dict(usa="erguido", cuerpo="cabeza", altura=1.35, inclinacion=30),
        "meta": dict(usa="llegar", cuerpo="pelvis", destino="meta", radio=0.4, plano=True),
        "rumbo": dict(usa="mirar", cuerpo="pelvis", objeto="meta", margen=15),
    },
}
ENTREGA = {
    "erguido": ["altura", "inclinacion", "adelante", "logrado"], "mirar": ["angulo", "derecha", "arriba", "logrado"],
    "llegar": ["distancia", "logrado"], "sostener": ["mano", "altura", "logrado"],
    "llevar": ["mano", "distancia", "altura", "logrado"],
}

# Nombre, escena, pose, título, qué se ve, la lección que se muestra con el maestro, intentos y variación.
EXPERIMENTOS = [
    ("sentado", "sentado", "sentado", "Sentado", "Sentado, con alguien que le ofrece una cosa: sostener la cabeza, mirar, tocar, agarrar y llevar a la boca.", "tocar", None, None),
    ("mover", "mesa", "sentado", "Mover un cubo", "Tomar el cubo de la mesa y dejarlo sobre la bandeja, una y otra vez.", "mover", ("tarea", 12), {"cubo": [0.015, 0.005, 0]}),
    ("comer", "mesa", "sentado", "Comer de la mesa", "Tomar de la mesa algo de comer y llevarlo a la boca, una y otra vez.", "comer", ("boca", 15), {"cubo": [0.015, 0.005, 0]}),
    ("de-pie", "habitacion", "de_pie", "De pie", "De pie y suelto, con un andador que puede sostenerlo: aguantar, dar pasos y caminar.", "andar", None, None),
    ("ir", "habitacion", "ante_la_meta", "Ir hasta la meta", "Caminar hasta la meta, que cada vez está en otro lugar.", "ir", ("meta", 40), {"meta": [0.5, 1.6, 0]}),
    ("buscar", "habitacion", "de_espaldas", "Buscar la meta", "La meta está detrás: hay que darse la vuelta y caminar hasta ella.", "buscar", ("meta", 40), {"meta": [0.5, 1.6, 0]}),
    ("acostado", "habitacion", "acostado", "Acostado", "Boca arriba en una colchoneta: descansar y dormir.", "dormir", None, None),
]


def nervios_solo(nombre):
    escena, postura, fijos, otras = SOLO[nombre]
    nervios.escribir(
        AQUI / "nervios" / f"{nombre}.toml",
        f"Une el cuerpo de modelos/{escena}.xml con human-brain-little, sin maestro.",
        nervios.sentidos(postura),
        nervios.ordenes() | {f"motor/{motor}": nervios.fijo(v) for motor, v in fijos.items()} | otras,
    )


def nervios_con_maestro(escena):
    medidas = [f"{medidor}/{id}" for medidor, m in MEDIDAS[escena].items() for id in ENTREGA[m["usa"]]]
    nervios.escribir(
        AQUI / "nervios" / f"maestro-{escena}.toml",
        f"Une el cuerpo de modelos/{escena}.xml con el entrenador de human-brain-little.\n\n"
        "Lo que va en `maestro` no lo siente el alumno: el entrenador lo aparta, y con eso lo guía y lo examina.",
        nervios.sentidos(SOLO[escena][1]) | nervios.del_maestro(CUERPOS[escena], GIRAN[escena], medidas),
        nervios.ordenes() | nervios.ordenes_del_maestro(MOVIBLES[escena]),
    )


def experimento(id, escena, pose, titulo, descripcion, leccion, intentos, variacion):
    for maestro in (False, True):
        cuales = f"maestro-{escena}" if maestro else id if id in SOLO else escena
        cabecera = "Lo escribe generar.py: los cambios van ahí, no aquí."
        como = (
            f"Antes de iniciar, ponga en marcha el entrenador: python -m entrenamiento.fisica mostrar {leccion}"
            if maestro else "Antes de iniciar, ponga en marcha el cerebro: python -m cerebro.interfaz"
        )
        lineas = [
            f"# {cabecera}", f'nombre = "{titulo}{", con maestro" if maestro else ""}"', f'descripcion = "{descripcion} {como}"',
            f'modelo = "../modelos/{escena}.xml"', f'pose = "{pose}"', "", "[control]", 'tipo = "cerebro"',
            'direccion = "127.0.0.1:8765"', f'nervios = "../nervios/{cuales}.toml"',
            "cada_ms = 20", "grabar = true",
        ]
        for nombre, medida in MEDIDAS[escena].items():
            lineas += ["", f"[medidas.{nombre}]", *(f"{k} = {nervios.texto(v)}" for k, v in medida.items())]
        if intentos:
            medidor, segundos = intentos
            lineas += ["", "[intentos]", f'logro = "medida/{medidor}/logrado"', f"segundos = {segundos}", "tras_lograrlo = 1"]
        if variacion:
            lineas += ["", "[variacion.objetos]", *(f"{k} = {nervios.texto(v)}" for k, v in variacion.items())]
        ruta = AQUI / "experimentos" / f"{'maestro-' if maestro else ''}{id}.toml"
        ruta.write_text("\n".join(lineas) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    sentado()
    en_la_mesa()
    habitacion()
    for nombre in SOLO:
        nervios_solo(nombre)
    for escena in MEDIDAS:
        nervios_con_maestro(escena)
    for datos in EXPERIMENTOS:
        experimento(*datos)
