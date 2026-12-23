"""Los nervios: qué canal del cuerpo es cada sentido del cerebro, y qué músculo mueve cada orden.

Lo usa `generar.py`. Los nombres son los de human-brain-little: ángulos de −1 a 1 con la flexión
positiva, y la piel como una lámina en la que `u` va del pie a la mano y `v` rodea el miembro.
"""

import math

from cuerpo import CUELLO, DEDOS, GUIA, LADOS, MANO_ABIERTA, MANO_CERRADA, POR_LADO, TRONCO

# Lo que abarca cada ojo, que la cabeza no tapa: el cerebro recorta de ahí hacia dónde mira.
CAMPO, PIXELES = (210, 160), (70, 53)
CABEZA = ("cabeza", "mandibula", "ojo_I", "ojo_D")
# Con cuántos newtons apoya una zona de piel para que se sienta como 1, donde empieza a doler.
APOYO = dict(palma=40, dedos=30, pulgar=20, brazo=150, pie=1000, dedos_pie=500, pierna=300, muslo=600,
             nalgas=1000, espalda=800, nuca=165, cara=20)


def numero(v):
    return f"{v:.6g}"


def texto(v):
    """Un valor en TOML."""
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, str):
        return f'"{v}"'
    if isinstance(v, (int, float)):
        return numero(v)
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{k} = {texto(x)}" for k, x in v.items()) + " }"
    return "[" + ", ".join(texto(x) for x in v) + "]"


def fijo(v):
    return {"valor": v}


def suma(canales, escala=1.0):
    """Los orígenes se promedian: se multiplica por cuántos son."""
    canales = list(canales)
    return {"de": canales if len(canales) > 1 else canales[0], "escala": len(canales) * escala}


def articulaciones():
    """Nombre en el cerebro -> (canal del ángulo, canal de la velocidad, valores en −1, 0 y 1)."""
    todas = {}
    for lado in LADOS:
        for nombre, art in POR_LADO.items():
            giro = f"articulacion/{nombre}_{lado}"
            todas[f"{nombre}_{lado}"] = giro + "/angulo", giro + "/velocidad", [math.radians(g) for g in art.grados]
        # El tronco se siente en la diagonal de los músculos de ese lado, y la mano, en su tendón.
        flanco, mano = f"musculo/tronco_{lado}_flexor", f"musculo/dedos_mano_{lado}_flexor"
        cuello = "articulacion/cuello"
        todas[f"tronco_{lado}"] = flanco + "/largo", flanco + "/velocidad", [math.radians(g) for g in TRONCO.grados]
        todas[f"cuello_{lado}"] = cuello + "/angulo", cuello + "/velocidad", [math.radians(g) for g in CUELLO.grados]
        medio = (MANO_ABIERTA + MANO_CERRADA) / 2
        todas[f"dedos_mano_{lado}"] = mano + "/largo", mano + "/velocidad", [MANO_ABIERTA, medio, MANO_CERRADA]
    return todas


def piel(sentado):
    """Cada zona: parte, lado, u, v, radio y presión."""
    zonas = []
    for lado in LADOS:
        dedos = [f"cuerpo/{dedo}_{i}_{lado}/contacto" for dedo in DEDOS for i in (1, 2)]
        zonas += [
            ("mano", lado, 0.35, 0.0, 0.3, suma([f"cuerpo/mano_{lado}/contacto", f"cuerpo/dedos_{lado}/contacto"], 1 / APOYO["palma"])),
            ("mano", lado, 0.8, 0.15, 0.25, suma(dedos, 1 / APOYO["dedos"])),
            ("mano", lado, 0.6, 0.85, 0.2, suma([f"cuerpo/pulgar_{i}_{lado}/contacto" for i in (1, 2)], 1 / APOYO["pulgar"])),
            ("brazo", lado, 0.75, 0.0, 0.3, suma([f"cuerpo/antebrazo_{lado}/contacto"], 1 / APOYO["brazo"])),
            ("brazo", lado, 0.25, 0.5, 0.3, suma([f"cuerpo/brazo_{lado}/contacto"], 1 / APOYO["brazo"])),
            ("pie", lado, 0.15, 0.5, 0.25, suma([f"sensor/talon_{lado}"], 1 / APOYO["pie"])),
            ("pie", lado, 0.6, 0.5, 0.3, suma([f"sensor/planta_{lado}"], 1 / APOYO["pie"])),
            ("pie", lado, 0.9, 0.5, 0.2, suma([f"cuerpo/dedos_pie_{lado}/contacto"], 1 / APOYO["dedos_pie"])),
            ("pierna", lado, 0.2, 0.5, 0.3, suma([f"cuerpo/pierna_{lado}/contacto"], 1 / APOYO["pierna"])),
            ("pierna", lado, 0.8, 0.5, 0.35, suma([f"cuerpo/muslo_{lado}/contacto"], 1 / APOYO["muslo"])),
        ]
    # Con la pelvis sujeta no hay choque que medir: el asiento se siente igual.
    nalgas = fijo(0.35) if sentado else suma(["cuerpo/pelvis/contacto"], 1 / APOYO["nalgas"])
    zonas += [
        ("tronco", "ambos", 0.05, 0.5, 0.3, nalgas),
        ("tronco", "ambos", 0.4, 0.5, 0.4, suma(["cuerpo/torax/contacto"], 1 / APOYO["espalda"])),
        ("tronco", "ambos", 1.0, 0.5, 0.3, suma(["cuerpo/cabeza/contacto"], 1 / APOYO["nuca"])),
        ("V2", "ambos", 0.5, 0.5, 0.4, suma(["sensor/cara"], 1 / APOYO["cara"])),
        ("V3", "ambos", 0.5, 0.5, 0.4, suma(["cuerpo/mandibula/contacto"], 1 / APOYO["cara"])),
    ]
    return zonas


def sentidos(postura):
    """Lo que siente cualquier cerebro en este cuerpo. `postura`: de_pie, sentado o tumbado."""
    s = {
        "cabeza.giro": [
            "cuerpo/cabeza/giro_propio/z", {"de": "cuerpo/cabeza/giro_propio/y", "escala": -1},
            "cuerpo/cabeza/giro_propio/x",
        ],
        "cabeza.aceleracion": "cuerpo/cabeza/aceleracion_propia",
    }
    for lado in LADOS:
        s[f"vista.{lado}"] = dict(ojo=f"ojo_{lado}", campo=CAMPO, pixeles=PIXELES, no_ve=CABEZA)
    s |= {"vista.campo": fijo(CAMPO), "vista.proyeccion": fijo("angular"), "vista.mirada": fijo("recorte")}
    for nombre, (angulo, velocidad, puntos) in articulaciones().items():
        s[f"articulaciones.{nombre}.angulo"] = dict(de=angulo, rango=puntos, a=[-1, 0, 1])
        s[f"articulaciones.{nombre}.velocidad"] = dict(de=velocidad, escala=2 / (puntos[2] - puntos[0]))
    for i, (parte, lado, u, v, radio, presion) in enumerate(piel(postura == "sentado")):
        for campo, valor in dict(parte=parte, lado=lado, u=u, v=v, radio=radio).items():
            s[f"tacto.{i}.{campo}"] = fijo(valor)
        s[f"tacto.{i}.presion"] = presion
    s["postura.tipo"] = fijo(postura)
    return s


def ordenes():
    """Lo que mueve un cerebro: sus 40 músculos, el giro de la cabeza y la mandíbula."""
    m = {
        f"motor/{nombre}_{tipo}": f"articulaciones.{nombre}.{tipo}"
        for nombre in articulaciones() for tipo in ("flexor", "extensor")
    }
    return m | {
        "motor/cabeza_giro": "cabeza.giro", "motor/cabeza_lado": "cabeza.ladeo", "motor/mandibula": "boca.mandibula",
    }


def guiadas():
    """Lo que un maestro puede llevar: nombre -> canales de su ángulo, y su velocidad."""
    todas = {}
    for lado in LADOS:
        for nombre in POR_LADO:
            todas[f"{nombre}_{lado}"] = f"articulacion/{nombre}_{lado}/angulo", f"articulacion/{nombre}_{lado}/velocidad"
        mano = f"musculo/guia_dedos_mano_{lado}"
        todas[f"dedos_mano_{lado}"] = mano + "/largo", mano + "/velocidad"
    for nombre in ("tronco", "cuello", *(n for n in GUIA if n != "dedos_mano")):
        todas[nombre] = f"articulacion/{nombre}/angulo", f"articulacion/{nombre}/velocidad"
    return todas


def del_maestro(cuerpos, giran, medidas):
    """Lo que ve un maestro y el alumno no: va aparte, en `maestro`, y el entrenador se lo queda."""
    s = {}
    for nombre, (angulo, velocidad) in guiadas().items():
        s[f"maestro.q.{nombre}"] = angulo
        s[f"maestro.v.{nombre}"] = velocidad
        s[f"maestro.par.{nombre}"] = suma([f"musculo/{parte}_{nombre}/fuerza" for parte in ("guia", "freno")])
    for nombre in cuerpos:
        s[f"maestro.lugar.{nombre}"] = f"cuerpo/{nombre}/posicion"
    for nombre in giran:
        s[f"maestro.giro.{nombre}"] = f"cuerpo/{nombre}/rotacion"
    for medida in medidas:
        medidor, cual = medida.split("/")
        s[f"maestro.medidas.{medidor}.{cual}"] = f"medida/{medida}"
    return s


def ordenes_del_maestro(otras):
    m = {
        f"motor/{parte}_{nombre}": f"maestro.{parte}.{nombre}"
        for nombre in guiadas() for parte in ("guia", "freno")
    }
    return m | {f"motor/{motor}": f"maestro.motores.{motor}" for motor in otras}


def escribir(ruta, explicacion, siente, mueve):
    lineas = [f"# {linea}".rstrip() for linea in explicacion.split("\n")]
    lineas += ["#", "# Lo escribe generar.py: los cambios van en nervios.py, no aquí.", "", "formato = 1", "", "[siente]"]
    lineas += [f'"{clave}" = {texto(valor)}' for clave, valor in siente.items()]
    lineas += ["", "[mueve]"]
    lineas += [f'"{clave}" = {texto(valor)}' for clave, valor in mueve.items()]
    ruta.write_text("\n".join(lineas) + "\n", encoding="utf-8", newline="\n")
