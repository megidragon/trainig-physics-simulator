// Une varios modelos en uno antes de compilarlo. Aparte de bridge.c porque trabaja sobre la
// descripción editable (mjSpec) y no sobre el modelo ya compilado.

#include <mujoco/mujoco.h>
#include <stdlib.h>
#include <string.h>

mjSpec* sb_spec_load(const char* path, char* error, int size) {
  return mj_parseXML(path, NULL, error, size);
}

void sb_spec_free(mjSpec* s) { mj_deleteSpec(s); }

const char* sb_spec_error(mjSpec* s) { return mjs_getError(s); }

mjModel* sb_spec_compile(mjSpec* s) { return mj_compile(s, NULL); }

int sb_spec_has_bodies(mjSpec* s) {
  return mjs_firstChild(mjs_findBody(s, "world"), mjOBJ_BODY, 0) != NULL;
}

static int same(const mjString* a, const char* b) { return !strcmp(mjs_getString(a), b); }

// Los contactos declarados, los sensores y los tendones nombran formas. Si una se quitara, al
// unir los modelos se referirían en silencio a otra que se llame igual.

static int delete_pairs(mjSpec* s, const char* geom) {
  mjsElement* element = mjs_firstElement(s, mjOBJ_PAIR);
  while (element) {
    mjsElement* next = mjs_nextElement(s, element);
    const mjsPair* pair = mjs_asPair(element);
    if ((same(pair->geomname1, geom) || same(pair->geomname2, geom)) && mjs_delete(s, element)) {
      return 1;
    }
    element = next;
  }
  return 0;
}

static int is_measured(mjSpec* s, const char* geom) {
  for (mjsElement* e = mjs_firstElement(s, mjOBJ_SENSOR); e; e = mjs_nextElement(s, e)) {
    const mjsSensor* sensor = mjs_asSensor(e);
    if ((sensor->objtype == mjOBJ_GEOM && same(sensor->objname, geom)) ||
        (sensor->reftype == mjOBJ_GEOM && same(sensor->refname, geom))) {
      return 1;
    }
  }
  return 0;
}

static int is_wrapped(mjSpec* s, const mjsElement* geom) {
  for (mjsElement* e = mjs_firstElement(s, mjOBJ_TENDON); e; e = mjs_nextElement(s, e)) {
    const mjsTendon* tendon = mjs_asTendon(e);
    for (int i = 0; i < mjs_getWrapNum(tendon); i++) {
      if (mjs_getWrapTarget(mjs_getWrap(tendon, i)) == geom) return 1;
    }
  }
  return 0;
}

// El nombre de una forma fija al mundo que no se puede quitar, o NULL si no hay ninguna.
const char* sb_spec_needed(mjSpec* s) {
  mjsBody* world = mjs_findBody(s, "world");
  mjsElement* geom = mjs_firstChild(world, mjOBJ_GEOM, 0);
  for (; geom; geom = mjs_nextChild(world, geom, 0)) {
    const char* name = mjs_getString(mjs_getName(geom));
    if (name[0] && (is_measured(s, name) || is_wrapped(s, geom))) return name;
  }
  return NULL;
}

// Quita las formas y las luces fijas al mundo. Los sitios y las cámaras se quedan: no influyen
// en nada por sí solos, y puede haber tendones, uniones o motores que los usen. Devuelve 0 si
// pudo.
int sb_spec_clear_world(mjSpec* s) {
  static const mjtObj types[] = {mjOBJ_GEOM, mjOBJ_LIGHT};
  mjsBody* world = mjs_findBody(s, "world");
  for (int i = 0; i < 2; i++) {
    mjsElement* element = mjs_firstChild(world, types[i], 0);
    while (element) {
      mjsElement* next = mjs_nextChild(world, element, 0);
      const char* name = mjs_getString(mjs_getName(element));
      if (types[i] == mjOBJ_GEOM && name[0] && delete_pairs(s, name)) return 1;
      if (mjs_delete(s, element)) return 1;
      element = next;
    }
  }
  return 0;
}

static int is_world(const mjString* name) {
  // Sin nombre, el segundo cuerpo de una unión es el mundo.
  return !mjs_getString(name)[0] || same(name, "world");
}

// MuJoCo mueve los cuerpos agregados, pero no los puntos del mundo a los que estén unidos.
static void move_equalities(mjSpec* s, const double pos[3]) {
  for (mjsElement* e = mjs_firstElement(s, mjOBJ_EQUALITY); e; e = mjs_nextElement(s, e)) {
    mjsEquality* equality = mjs_asEquality(e);
    int weld = equality->type == mjEQ_WELD;
    if ((!weld && equality->type != mjEQ_CONNECT) || equality->objtype != mjOBJ_BODY) continue;
    // El punto unido, visto desde cada cuerpo. En `weld` va primero el del segundo, y sin giro
    // el del primero lo calcula MuJoCo.
    double *anchor = equality->data, *relative = equality->data + 3, *turn = equality->data + 6;
    if (is_world(weld ? equality->name2 : equality->name1)) mju_addTo3(anchor, pos);
    if (weld && is_world(equality->name1) && mju_norm(turn, 4) > 0) mju_addTo3(relative, pos);
  }
}

// Tampoco mueve las poses, que guardan dónde está cada cuerpo suelto. Devuelve 0 si pudo.
static int move_keys(mjSpec* s, const double pos[3]) {
  mjsBody* world = mjs_findBody(s, "world");
  for (mjsElement* e = mjs_firstElement(s, mjOBJ_KEY); e; e = mjs_nextElement(s, e)) {
    mjsKey* key = mjs_asKey(e);
    int nq = 0, nm = 0;
    const double* qpos = mjs_getDouble(key->qpos, &nq);
    const double* mpos = mjs_getDouble(key->mpos, &nm);
    double* moved = malloc((nq + nm + 1) * sizeof(double));
    if (!moved) return 1;
    for (int i = 0; i < nq; i++) moved[i] = qpos[i];
    for (int i = 0; i < nm; i++) moved[nq + i] = mpos[i] + pos[i % 3];
    int at = 0;
    mjsElement* joint = mjs_firstChild(world, mjOBJ_JOINT, 1);
    for (; joint; joint = mjs_nextChild(world, joint, 1)) {
      mjtJoint type = mjs_asJoint(joint)->type;
      if (type == mjJNT_FREE && at + 3 <= nq) mju_addTo3(moved + at, pos);
      at += type == mjJNT_FREE ? 7 : type == mjJNT_BALL ? 4 : 1;
    }
    if (nq) mjs_setDouble(key->qpos, moved, nq);
    if (nm) mjs_setDouble(key->mpos, moved + nq, nm);
    free(moved);
  }
  return 0;
}

// Copia todo `child` en el mundo de `parent`. Devuelve 0 si pudo.
int sb_spec_attach(mjSpec* parent, mjSpec* child, const char* prefix, const double pos[3]) {
  // Sin copiar, el modelo unido dependería de que `child` siga existiendo.
  if (mjs_setDeepCopy(parent, 1)) return 1;
  mjsFrame* frame = mjs_addFrame(mjs_findBody(parent, "world"), NULL);
  if (!frame) return 1;
  mju_copy3(frame->pos, pos);
  move_equalities(child, pos);
  if (move_keys(child, pos)) return 1;
  return mjs_attach(frame->element, child->element, prefix, "") == NULL;
}
