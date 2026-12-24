"""El cuerpo: medidas, articulaciones, músculos, maestro y piel.

Lo usa `generar.py`. Todo en metros, kilogramos y N·m; los ángulos, en grados. El cuerpo mira
hacia +x, tiene la izquierda en +y y arriba en +z. Lado I es el izquierdo y D, el derecho.
"""

import math
import xml.etree.ElementTree as ET

LADOS = ("I", "D")

# Largo de cada tramo. De pie mide 1,74 m.
MUSLO, PIERNA, TOBILLO = 0.44, 0.42, 0.06
CADERA_LADO, CADERA_ALTO = 0.09, TOBILLO + PIERNA + MUSLO
CINTURA = 0.10  # de la cadera a donde se dobla el tronco
HOMBRO_LADO, HOMBRO_ALTO = 0.19, 0.38  # el alto, desde la cintura
BRAZO, ANTEBRAZO = 0.30, 0.26
NUCA = 0.45  # de la cintura a donde gira la cabeza
# El codo se dobla hacia dentro, para que la mano llegue a la boca y las dos se encuentren.
CODO_ADENTRO = 42
# Los dedos salen de la palma inclinados, así agarran desde arriba con el antebrazo tendido.
MANO_INCLINADA = 45


class Articulacion:
    """Un giro con sus dos músculos y lo que hace falta para que un maestro lo guíe.

    grados     ángulo en −1 (todo extendido), 0 y +1 (todo flexionado) para el cerebro
    fuerza     par máximo del flexor y del extensor
    rapidez    a cuántos rad/s un músculo ya no hace fuerza
    pasiva     par de los tejidos por radián de separación de `reposo`
    guia       par por radián y por rad/s con que lo lleva el maestro
    """

    def __init__(self, eje, grados, fuerza, rapidez, pasiva, reposo, roce, inercia, guia):
        self.eje, self.grados, self.fuerza, self.rapidez = eje, grados, fuerza, rapidez
        self.pasiva, self.reposo, self.roce, self.inercia, self.guia = pasiva, reposo, roce, inercia, guia

    @property
    def rango(self):
        return self.grados[0], self.grados[2]


ADELANTE, ATRAS = "0 -1 0", "0 1 0"  # hacia dónde lleva la flexión lo que cuelga

# Una por lado. El orden es el del cerebro.
POR_LADO = {
    "dedos_pie": Articulacion(ATRAS, (-30, 0, 30), (15, 25), 12, 3, 0, 0.3, 0.002, (40, 1.5)),
    "tobillo": Articulacion(ADELANTE, (-25, 0, 40), (45, 160), 12, 8, 0, 2, 0.02, (400, 20)),
    "rodilla": Articulacion(ATRAS, (0, 40, 140), (120, 220), 14, 3, 20, 2, 0.03, (500, 30)),
    "cadera": Articulacion(ADELANTE, (-20, 30, 120), (150, 250), 12, 6, 15, 4, 0.04, (600, 50)),
    "hombro": Articulacion(ADELANTE, (-50, 20, 170), (80, 80), 12, 2, 10, 1.5, 0.02, (400, 26)),
    "codo": Articulacion(ADELANTE, (0, 60, 145), (70, 55), 14, 1.5, 30, 0.8, 0.01, (200, 10)),
    "muneca": Articulacion(ATRAS, (-60, 0, 70), (15, 10), 16, 0.8, 0, 0.2, 0.002, (40, 1.2)),
}
# En el medio del cuerpo. Los músculos de los dos lados tiran del mismo giro.
#
# Los del tronco van en diagonal: el flexor de un lado dobla adelante y hacia ese lado, y su contrario
# lo deshace. Así cada par de músculos es una sola articulación para el cerebro, y entre los dos lados
# mandan sobre los dos giros.
TRONCO = Articulacion(ATRAS, (-25, 0, 80), (75, 130), 8, 25, 0, 8, 0.05, (900, 90))
CUELLO = Articulacion(ATRAS, (-40, 0, 50), (12, 18), 12, 3, 0, 0.8, 0.01, (60, 4))
# Cuánto inclina hacia su lado, por cada grado que dobla adelante. Con esto, los dos músculos que tiran
# hacia un lado hacen 148 N·m: un hombre sano hace 147, casi lo mismo que hacia adelante (McNeill, 1980).
FLANCO = 0.72
# Lo que en la mano tira a la vez de los dedos y del pulgar: cuánto de cada nudillo.
DEDOS = ("indice", "medio", "anular")
TENDON = {"nudillo": 0.3, "falange": 0.12, "pulgar_1": 1.5, "pulgar_2": 0.7}
MANO_ABIERTA, MANO_CERRADA = -1.7, 1.9  # largo del tendón, en rad
# Con cuánta fuerza lleva un maestro lo que no tiene su propia ficha: par por rad y por rad/s.
GUIA = {
    "dedos_mano": (4, 0.1), "tronco_lado": (700, 70), "cuello_giro": (40, 3), "cuello_lado": (40, 3),
    "mandibula": (8, 0.2),
}
ESPEJO = {"I": -1, "D": 1}  # giro hacia dentro de cada brazo, alrededor de la vertical

PIEL, PELO = "0.86 0.67 0.53 1", "0.24 0.17 0.12 1"
CAMISA, PANTALON, ZAPATO = "0.36 0.55 0.60 1", "0.24 0.29 0.37 1", "0.13 0.14 0.16 1"
OCULTO = "0 0 0 0"


def n(*valores):
    """Números para un atributo, sin ceros de más."""
    return " ".join(f"{v:.6g}" for v in valores)


def nodo(padre, etiqueta, **atributos):
    limpios = {k.rstrip("_"): v if isinstance(v, str) else n(v) for k, v in atributos.items()}
    return ET.SubElement(padre, etiqueta, limpios)


def pieza(cuerpo, tipo, masa, color, **atributos):
    return nodo(cuerpo, "geom", type=tipo, mass=masa, rgba=color, **atributos)


def marca(cuerpo, nombre, lugar, **atributos):
    """Un punto del cuerpo del que interesa saber dónde está. No se ve ni choca."""
    punto = nodo(cuerpo, "body", name=nombre, pos=lugar, **atributos)
    nodo(punto, "geom", class_="marca")
    return punto


def bisagra(cuerpo, nombre, art, eje=None):
    nodo(
        cuerpo, "joint", name=nombre, axis=eje or art.eje, range=n(*art.rango), damping=art.roce,
        armature=art.inercia, stiffness=art.pasiva, springref=art.reposo,
    )


def cuerpo(mundo, lugar, libre):
    """Añade el cuerpo entero. `libre`: suelto en el espacio; si no, con la pelvis sujeta."""
    pelvis = nodo(mundo, "body", name="pelvis", pos=n(*lugar))
    if libre:
        nodo(pelvis, "freejoint", name="cuerpo")
    pieza(pelvis, "capsule", 11.5, PANTALON, fromto=n(-0.01, -0.075, 0.01, -0.01, 0.075, 0.01), size="0.095")
    nodo(pelvis, "site", name="arnes")

    torax = nodo(pelvis, "body", name="torax", pos=n(0, 0, CINTURA))
    bisagra(torax, "tronco", TRONCO)
    nodo(
        torax, "joint", name="tronco_lado", axis="-1 0 0", range="-25 25", damping="8",
        armature="0.05", stiffness="40",
    )
    pieza(torax, "capsule", 5.5, CAMISA, fromto=n(0, -0.06, 0.03, 0, 0.06, 0.03), size="0.092")
    pieza(torax, "capsule", 6.5, CAMISA, fromto=n(0, -0.07, 0.14, 0, 0.07, 0.14), size="0.1")
    pieza(torax, "capsule", 7.5, CAMISA, fromto=n(0, -0.085, 0.26, 0, 0.085, 0.26), size="0.108")
    pieza(torax, "capsule", 3.8, CAMISA, fromto=n(0, -0.14, 0.365, 0, 0.14, 0.365), size="0.052")
    pieza(torax, "capsule", 1.1, PIEL, fromto=n(0, 0, 0.38, 0.005, 0, NUCA), size="0.05")
    cabeza(torax)
    for lado in LADOS:
        brazo(torax, lado)
        pierna(pelvis, lado)


def cabeza(torax):
    cabeza = nodo(torax, "body", name="cabeza", pos=n(0.005, 0, NUCA))
    bisagra(cabeza, "cuello", CUELLO)
    comun = dict(damping="0.6", armature="0.01")
    nodo(cabeza, "joint", name="cuello_giro", axis="0 0 -1", range="-75 75", stiffness="3", **comun)
    nodo(cabeza, "joint", name="cuello_lado", axis="-1 0 0", range="-35 35", stiffness="9", **comun)
    pieza(cabeza, "ellipsoid", 3.9, PIEL, pos="0.012 0 0.14", size="0.098 0.076 0.122")
    pieza(cabeza, "ellipsoid", 0.4, PELO, pos="-0.012 0 0.163", size="0.098 0.082 0.112")
    pieza(cabeza, "capsule", 0.02, PIEL, fromto="0.105 0 0.150 0.119 0 0.124", size="0.011")
    pieza(cabeza, "ellipsoid", 0.02, "0.66 0.34 0.31 1", pos="0.100 0 0.094", size="0.010 0.024 0.006")
    nodo(cabeza, "site", name="cara", type="ellipsoid", pos="0.06 0 0.1", size="0.075 0.08 0.075")
    for lado, y in (("I", 0.032), ("D", -0.032)):
        ojo = nodo(cabeza, "body", name=f"ojo_{lado}", pos=n(0.093, y, 0.158))
        for color, x, radio in (("0.96 0.96 0.94 1", 0, 0.013), ("0.10 0.09 0.08 1", 0.0085, 0.0065)):
            nodo(ojo, "geom", class_="adorno", type="sphere", pos=n(x, 0, 0), size=n(radio), rgba=color)
    marca(cabeza, "nariz", "0.118 0 0.118")
    marca(cabeza, "boca", "0.108 0 0.086")
    mandibula = nodo(cabeza, "body", name="mandibula", pos="0.01 0 0.105")
    nodo(
        mandibula, "joint", name="mandibula", axis=ATRAS, range="0 28", damping="0.05",
        armature="0.001", stiffness="0.6",
    )
    pieza(mandibula, "capsule", 0.12, PIEL, fromto="0.062 -0.018 -0.045 0.062 0.018 -0.045", size="0.024")
    pieza(mandibula, "ellipsoid", 0.02, "0.70 0.36 0.33 1", pos="0.089 0 -0.022", size="0.009 0.022 0.007")


def brazo(torax, lado):
    y = HOMBRO_LADO if lado == "I" else -HOMBRO_LADO
    brazo = nodo(torax, "body", name=f"brazo_{lado}", pos=n(0, y, HOMBRO_ALTO))
    bisagra(brazo, f"hombro_{lado}", POR_LADO["hombro"])
    pieza(brazo, "capsule", 1.2, CAMISA, fromto=n(0, 0, -0.01, 0, 0, -0.15), size="0.046")
    pieza(brazo, "capsule", 0.8, PIEL, fromto=n(0, 0, -0.15, 0, 0, -BRAZO), size="0.038")

    # A partir del codo, todo el brazo mira un poco hacia dentro.
    giro = n(0, 0, ESPEJO[lado] * CODO_ADENTRO)
    ante = nodo(brazo, "body", name=f"antebrazo_{lado}", pos=n(0, 0, -BRAZO), euler=giro)
    bisagra(ante, f"codo_{lado}", POR_LADO["codo"])
    pieza(ante, "capsule", 1.1, PIEL, fromto=n(0, 0, 0, 0, 0, -0.225), size="0.031")

    mano = nodo(ante, "body", name=f"mano_{lado}", pos=n(0, 0, -ANTEBRAZO))
    bisagra(mano, f"muneca_{lado}", POR_LADO["muneca"])
    pieza(mano, "box", 0.28, PIEL, pos="0.002 0 -0.033", size="0.022 0.038 0.032")

    # La base de los dedos y del pulgar, en el extremo de la palma.
    base = nodo(mano, "body", name=f"dedos_{lado}", pos="0.004 0 -0.052", euler=n(0, MANO_INCLINADA, 0))
    pieza(base, "box", 0.03, PIEL, pos="0.012 0 -0.008", size="0.026 0.036 0.012")
    marca(base, f"agarre_{lado}", "0 0 -0.063")
    dedo = dict(class_="dedo", type="capsule")
    for i, nombre in enumerate(DEDOS):
        primera = nodo(base, "body", name=f"{nombre}_1_{lado}", pos=n(0.03, 0.02 * (1 - i), -0.008))
        nodo(primera, "joint", name=f"{nombre}_1_{lado}", class_="nudillo")
        nodo(primera, "geom", fromto="0 0 0 0 0 -0.045", **dedo)
        segunda = nodo(primera, "body", name=f"{nombre}_2_{lado}", pos="0 0 -0.045")
        nodo(segunda, "joint", name=f"{nombre}_2_{lado}", class_="falange")
        nodo(segunda, "geom", fromto="0 0 0 0 0 -0.03", **dedo)
    pulgar = nodo(base, "body", name=f"pulgar_1_{lado}", pos="-0.03 0 0.002")
    # El tope del pulgar sostiene lo agarrado: los dedos lo aprietan contra él.
    nodo(
        pulgar, "joint", name=f"pulgar_1_{lado}", axis=ADELANTE, range="-45 5", damping="0.03",
        armature="0.0005", stiffness="0.05", springref="-20",
    )
    nodo(pulgar, "geom", fromto="0 0 0 0 0 -0.05", size="0.01", **dedo)
    punta = nodo(pulgar, "body", name=f"pulgar_2_{lado}", pos="0 0 -0.05")
    nodo(
        punta, "joint", name=f"pulgar_2_{lado}", axis=ADELANTE, range="0 10", damping="0.02",
        armature="0.0005",
    )
    nodo(punta, "geom", fromto="0 0 0 0 0 -0.025", size="0.01", **dedo)


def pierna(pelvis, lado):
    y = CADERA_LADO if lado == "I" else -CADERA_LADO
    muslo = nodo(pelvis, "body", name=f"muslo_{lado}", pos=n(0, y, 0))
    bisagra(muslo, f"cadera_{lado}", POR_LADO["cadera"])
    pieza(muslo, "capsule", 7.0, PANTALON, fromto=n(0, 0, -0.02, 0, 0, -MUSLO + 0.02), size="0.068")
    pierna = nodo(muslo, "body", name=f"pierna_{lado}", pos=n(0, 0, -MUSLO))
    bisagra(pierna, f"rodilla_{lado}", POR_LADO["rodilla"])
    pieza(pierna, "capsule", 3.3, PANTALON, fromto=n(0, 0, 0, 0, 0, -PIERNA + 0.04), size="0.048")
    pie = nodo(pierna, "body", name=f"pie_{lado}", pos=n(0, 0, -PIERNA))
    bisagra(pie, f"tobillo_{lado}", POR_LADO["tobillo"])
    suela = TOBILLO - 0.022
    pieza(pie, "box", 0.7, ZAPATO, pos=n(0.03, 0, -suela), size="0.08 0.042 0.022")
    pieza(pie, "capsule", 0.15, ZAPATO, fromto=n(0, 0, 0, 0.05, 0, -0.03), size="0.032")
    # El talón y la parte de delante se sienten por separado.
    nodo(pie, "site", name=f"talon_{lado}", type="box", pos=n(-0.01, 0, -0.045), size="0.045 0.05 0.025")
    nodo(pie, "site", name=f"planta_{lado}", type="box", pos=n(0.075, 0, -0.045), size="0.04 0.05 0.025")
    dedos = nodo(pie, "body", name=f"dedos_pie_{lado}", pos=n(0.11, 0, -0.045))
    bisagra(dedos, f"dedos_pie_{lado}", POR_LADO["dedos_pie"])
    pieza(dedos, "box", 0.15, ZAPATO, pos="0.03 0 -0.002", size="0.03 0.042 0.013")


def musculo(motores, nombre, art, flexor, **donde):
    """Un músculo: solo tira, y menos cuanto más corto o más rápido se acorta."""
    a, b = map(math.radians, art.rango)
    medio, mitad = (a + b) / 2, (b - a) / 2
    par = art.fuerza[0 if flexor else 1]
    # El largo del extensor crece al flexionar: va con el signo cambiado.
    signo = 1 if flexor else -1
    fuerza = [par * (1 + 0.35 * signo * medio / mitad), -0.35 * par / mitad, -par / art.rapidez]
    nodo(
        motores, "general", name=nombre, class_="musculo", gear=n(signo), gainprm=n(*fuerza),
        forcerange=n(0, 1.5 * par), **donde,
    )


def guiar(motores, nombre, rigidez, freno, **donde):
    """Lo que usa un maestro para llevar un giro: par = fuerza·(rigidez·(deseado − real) − freno·rapidez).

    `guia_` recibe fuerza·deseado y `freno_` recibe fuerza, de 0 (suelto) a 1. La suma de los dos
    pares es lo que el maestro está poniendo: lo que al alumno le falta o le sobra. Por separado son
    grandes y se anulan, así que no llevan tope: quien guía no pide nada lejos de donde está el cuerpo."""
    comun = dict(class_="maestro", **donde)
    nodo(motores, "general", name=f"guia_{nombre}", gainprm=n(rigidez, 0, 0), ctrlrange="-7 7", **comun)
    nodo(motores, "general", name=f"freno_{nombre}", gainprm=n(0, -rigidez, -freno), ctrlrange="0 1", **comun)


def actuadores(modelo):
    """Los 40 músculos, lo que mueve la cabeza y la boca, y las manos del maestro."""
    motores = modelo.find("actuator")
    for lado in LADOS:
        donde = {nombre: dict(joint=f"{nombre}_{lado}") for nombre in POR_LADO}
        donde["tronco"] = dict(tendon=f"tronco_{lado}")
        donde["cuello"] = dict(joint="cuello")
        for nombre, art in {**POR_LADO, "tronco": TRONCO, "cuello": CUELLO}.items():
            for flexor, tipo in ((True, "flexor"), (False, "extensor")):
                musculo(motores, f"{nombre}_{lado}_{tipo}", art, flexor, **donde[nombre])
        mitad = (MANO_CERRADA - MANO_ABIERTA) / 2
        medio = (MANO_CERRADA + MANO_ABIERTA) / 2
        for signo, tipo in ((1, "flexor"), (-1, "extensor")):
            nodo(
                motores, "general", name=f"dedos_mano_{lado}_{tipo}", class_="musculo",
                tendon=f"mano_{lado}", gear=n(signo), forcerange="0 1.6",
                gainprm=n(1.1 * (1 + 0.25 * signo * medio / mitad), -0.25 * 1.1 / mitad, -0.03),
            )
    # Giro e inclinación de la cabeza, y mandíbula: el cerebro da una orden, no la de cada músculo.
    nodo(motores, "motor", name="cabeza_giro", joint="cuello_giro", gear="6", ctrlrange="-1 1")
    nodo(motores, "motor", name="cabeza_lado", joint="cuello_lado", gear="6", ctrlrange="-1 1")
    nodo(
        motores, "general", name="mandibula", joint="mandibula", gaintype="fixed", biastype="affine",
        gainprm=n(2 * math.radians(28)), biasprm="0 -2 -0.05", ctrlrange="0 1",
    )
    for lado in LADOS:
        for nombre, art in POR_LADO.items():
            guiar(motores, f"{nombre}_{lado}", *art.guia, joint=f"{nombre}_{lado}")
        guiar(motores, f"dedos_mano_{lado}", *GUIA["dedos_mano"], tendon=f"mano_{lado}")
    guiar(motores, "tronco", *TRONCO.guia, joint="tronco")
    guiar(motores, "cuello", *CUELLO.guia, joint="cuello")
    for nombre in ("tronco_lado", "cuello_giro", "cuello_lado", "mandibula"):
        guiar(motores, nombre, *GUIA[nombre], joint=nombre)


def tendones(modelo):
    tendones = modelo.find("tendon")
    for lado in LADOS:
        flanco = nodo(tendones, "fixed", name=f"tronco_{lado}")
        nodo(flanco, "joint", joint="tronco", coef="1")
        nodo(flanco, "joint", joint="tronco_lado", coef=n(FLANCO if lado == "I" else -FLANCO))
        mano = nodo(tendones, "fixed", name=f"mano_{lado}")
        for dedo in DEDOS:
            nodo(mano, "joint", joint=f"{dedo}_1_{lado}", coef=n(TENDON["nudillo"]))
            nodo(mano, "joint", joint=f"{dedo}_2_{lado}", coef=n(TENDON["falange"]))
        for parte in ("pulgar_1", "pulgar_2"):
            nodo(mano, "joint", joint=f"{parte}_{lado}", coef=n(TENDON[parte]))


def andador(modelo, lugar):
    """Un andador del que cuelga la pelvis. Acompaña hacia donde se camina, y no deja caer.

    Cada orden va de 0 (suelto) a 1. `alto` es la parte del peso que lleva: solo tira hacia arriba.
    Las ruedas ruedan hacia delante y no de costado, así que para cambiar de rumbo hay que girarlo.
    """
    x, y, z = lugar
    carro = nodo(modelo.find("worldbody"), "body", name="andador", pos=n(x, y, z))
    for eje, vector in (("x", "1 0 0"), ("y", "0 1 0")):
        nodo(carro, "joint", name=f"andador_{eje}", type="slide", axis=vector, damping="2")
    nodo(carro, "joint", name="andador_giro", axis="0 0 1", damping="12", armature="1")
    nodo(carro, "site", name="andador")
    barra = dict(class_="adorno", type="capsule", rgba="0.72 0.76 0.74 1")
    lado, atras, alto = 0.34, -0.38, 0.12
    for signo in (1, -1):
        for a, b in (
            ((atras, signo * lado, alto), (0.30, signo * lado, alto)),
            ((atras, signo * lado, alto), (atras - 0.06, signo * lado, 0.05 - z)),
            ((0.26, signo * lado, alto), (0.34, signo * lado, 0.05 - z)),
        ):
            nodo(carro, "geom", fromto=n(*a, *b), size="0.014", **barra)
        for donde in (atras - 0.06, 0.34):
            nodo(
                carro, "geom", class_="adorno", type="cylinder", size="0.05 0.012", euler="90 0 0",
                pos=n(donde, signo * lado, 0.05 - z), rgba=ZAPATO,
            )
    nodo(carro, "geom", fromto=n(atras, -lado, alto, atras, lado, alto), size="0.014", **barra)
    nodo(carro, "geom", type="sphere", size="0.01", mass="4", contype="0", conaffinity="0", rgba=OCULTO)

    motores = modelo.find("actuator")
    cuelga = dict(class_="maestro", site="arnes", refsite="andador", ctrlrange="0 1")
    peso = 690
    for nombre, gear, fuerza, tope in (
        ("alto", "0 0 1 0 0 0", (peso, -4000, -800), (0, 900)),
        ("adelante", "1 0 0 0 0 0", (0, -1500, -250), (-400, 400)),
        ("lado", "0 1 0 0 0 0", (0, -3000, -500), (-600, 600)),
        ("ladeo", "0 0 0 1 0 0", (0, -800, -80), (-250, 250)),
        ("cabeceo", "0 0 0 0 1 0", (0, -800, -80), (-250, 250)),
        ("giro", "0 0 0 0 0 1", (0, -300, -30), (-120, 120)),
    ):
        nodo(motores, "general", name=f"arnes_{nombre}", gear=gear, gainprm=n(*fuerza), forcerange=n(*tope), **cuelga)
    rueda = dict(class_="maestro", site="andador")
    nodo(motores, "general", name="ruedas", gear="0 1 0 0 0 0", gainprm="0 0 -500", ctrlrange="0 1", **rueda)
    nodo(motores, "general", name="empuje", gear="1 0 0 0 0 0", gainprm="120 0 0", ctrlrange="-1 1", **rueda)
    nodo(motores, "general", name="timon", gear="0 0 0 0 0 1", gainprm="20 0 0", ctrlrange="-1 1", **rueda)


def presentador(modelo, cosa, masa, lugar, giro):
    """Una mano que ofrece una cosa: la lleva a donde se le pide, y la suelta.

    `ofrece_x`, `_y`, `_z` y `_giro` son cuánto se aparta de como empezó, en metros y radianes, así
    que sin órdenes se queda quieto. `iman`, de 0 a 1, es con cuánta fuerza la tiene agarrada.
    """
    mundo, motores = modelo.find("worldbody"), modelo.find("actuator")
    vara = nodo(mundo, "body", name="presentador", pos=n(*lugar), euler=n(0, 0, giro))
    c, s = math.cos(math.radians(giro)), math.sin(math.radians(giro))
    for eje, vector in (("x", n(c, -s, 0)), ("y", n(s, c, 0)), ("z", "0 0 1")):
        nodo(vara, "joint", name=f"presentador_{eje}", type="slide", axis=vector)
        nodo(
            motores, "general", name=f"ofrece_{eje}", joint=f"presentador_{eje}", biastype="affine",
            gainprm="2000", biasprm="0 -2000 -90", ctrlrange="-2 2",
        )
    nodo(vara, "joint", name="presentador_giro", axis="0 0 1", armature="0.01")
    nodo(
        motores, "general", name="ofrece_giro", joint="presentador_giro", biastype="affine",
        gainprm="20", biasprm="0 -20 -0.9", ctrlrange="-3.2 3.2",
    )
    nodo(vara, "site", name="presentador")
    nodo(vara, "geom", type="sphere", size="0.004", mass="1", contype="0", conaffinity="0", rgba=OCULTO)
    nodo(vara, "geom", class_="adorno", type="capsule", fromto="0 0 0.05 0 0 0.6", size="0.003", rgba=ZAPATO)
    tira = dict(class_="maestro", site=cosa, refsite="presentador", ctrlrange="0 1")
    for i, eje in enumerate("xyz"):
        peso = 9.81 * masa if eje == "z" else 0
        gear = [0] * 6
        gear[i] = 1
        nodo(
            motores, "general", name=f"iman_{eje}", gear=n(*gear), gainprm=n(peso, -2000 * masa, -80 * masa),
            forcerange=n(-60 * masa, 60 * masa), **tira,
        )
        gear = [0] * 6
        gear[i + 3] = 1
        nodo(motores, "general", name=f"iman_giro_{eje}", gear=n(*gear), gainprm=n(0, -3 * masa, -0.12 * masa), **tira)


def tacto(modelo):
    """Donde la piel distingue zonas dentro de una misma pieza."""
    sensores = modelo.find("sensor")
    for lado in LADOS:
        for zona in ("talon", "planta"):
            nodo(sensores, "touch", name=f"{zona}_{lado}", site=f"{zona}_{lado}")
    nodo(sensores, "touch", name="cara", site="cara")


def base(nombre, paso=0.002):
    """Un modelo sin nada dentro: valores comunes, luz y suelo."""
    modelo = ET.Element("mujoco", model=nombre)
    nodo(modelo, "option", timestep=paso, integrator="implicitfast")
    comunes = nodo(modelo, "default")
    nodo(comunes, "geom", friction="1 0.02 0.001")
    nodo(comunes, "site", size="0.01", group="4")
    nodo(comunes, "general", gaintype="fixed", biastype="none")
    for clase, hijos in {
        "marca": [("geom", dict(type="sphere", size="0.008", mass="0.001", contype="0", conaffinity="0", rgba=OCULTO, group="4"))],
        "adorno": [("geom", dict(mass="0.001", contype="0", conaffinity="0"))],
        "dedo": [("geom", dict(size="0.008", mass="0.02", condim="4", friction="1.2 0.02 0.001", rgba=PIEL))],
        "nudillo": [("joint", dict(axis=ATRAS, range="-35 80", damping="0.02", armature="0.0005", stiffness="0.03", springref="25"))],
        "falange": [("joint", dict(axis=ATRAS, range="0 90", damping="0.01", armature="0.0005", stiffness="0.015", springref="25"))],
        "musculo": [("general", dict(gaintype="affine", ctrlrange="0 1"))],
        "maestro": [("general", dict(gaintype="affine"))],
        "mueble": [("geom", dict(type="box", rgba="0.62 0.66 0.64 1"))],
    }.items():
        clase = nodo(comunes, "default", class_=clase)
        for etiqueta, atributos in hijos:
            nodo(clase, etiqueta, **atributos)
    mundo = nodo(modelo, "worldbody")
    nodo(mundo, "light", pos="1 -1 3")
    nodo(mundo, "geom", name="suelo", type="plane", size="0 0 0.1", rgba="0.55 0.60 0.58 1")
    for seccion in ("contact", "tendon", "actuator", "sensor", "keyframe"):
        nodo(modelo, seccion)
    # Una pieza sujeta al mundo choca con las que nacen dentro de ella, si no se dice lo contrario.
    for hija in ("torax", "muslo_I", "muslo_D"):
        nodo(modelo.find("contact"), "exclude", body1="pelvis", body2=hija)
    # El vientre es blando: al sentarse, el muslo se le mete dentro.
    for muslo in ("muslo_I", "muslo_D"):
        nodo(modelo.find("contact"), "exclude", body1="torax", body2=muslo)
    return modelo


def postura(modelo, nombre, angulos, sueltos=None):
    """Guarda una postura inicial. `angulos` en grados por articulación; `sueltos`, lugar y giro de lo que está libre."""
    valores = []
    for giro in modelo.find("worldbody").iter():
        if giro.tag == "freejoint":
            valores += (sueltos or {}).get(giro.get("name")) or donde_esta(modelo, giro)
        elif giro.tag == "joint":
            valor = angulos.get(giro.get("name"), 0.0)
            valores.append(valor if giro.get("type") == "slide" else math.radians(valor))
    nodo(modelo.find("keyframe"), "key", name=nombre, qpos=n(*valores))


def donde_esta(modelo, giro):
    for cuerpo in modelo.find("worldbody"):
        if giro in list(cuerpo):
            # Lo suelto solo está girado alrededor de la vertical.
            mitad = math.radians(float((cuerpo.get("euler") or "0 0 0").split()[2])) / 2
            return [float(v) for v in cuerpo.get("pos").split()] + [math.cos(mitad), 0, 0, math.sin(mitad)]
    raise ValueError(f"{giro.get('name')} no está suelto en el mundo")


def en_los_dos(**angulos):
    """La misma postura en los dos lados."""
    return {f"{nombre}_{lado}": valor for nombre, valor in angulos.items() for lado in LADOS}


MANO_LISTA = {
    f"{parte}_{lado}": valor
    for lado in LADOS
    for parte, valor in {
        **{f"{dedo}_1": -20 for dedo in DEDOS}, **{f"{dedo}_2": 10 for dedo in DEDOS},
        "pulgar_1": -25, "pulgar_2": 5,
    }.items()
}


def escribir(modelo, ruta, explicacion):
    ET.indent(modelo)
    texto = ET.tostring(modelo, encoding="unicode").replace('" />', '"/>')
    aviso = "Lo escribe generar.py: los cambios van ahí o en cuerpo.py, no aquí."
    ruta.write_text(f"<!-- {explicacion}\n\n     {aviso} -->\n{texto}\n", encoding="utf-8", newline="\n")
