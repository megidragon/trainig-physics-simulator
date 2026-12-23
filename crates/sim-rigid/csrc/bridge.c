// Puente mínimo con MuJoCo. Las estructuras mjModel y mjData cambian entre versiones,
// así que su disposición en memoria solo la conoce este archivo, compilado contra los
// encabezados oficiales. Rust ve estructuras propias y pequeñas.

#include <mujoco/mjbatch.h>
#include <mujoco/mujoco.h>

typedef struct {
  int nq, nv, nu, nbody, ngeom, njnt, nsensor, nmesh, nhfield, ntendon, nstate;
  double timestep;
} SbSizes;

typedef struct {
  double mass;
  double com[3];  // centro de masa respecto del marco del cuerpo
  int root;       // cuerpo raíz del árbol al que pertenece
  int dofs;       // grados de libertad propios
} SbBody;

typedef struct {
  int type, body, group;
  int data;  // malla o relieve que usa, o -1
  double size[3], pos[3], quat[4];
  float rgba[4];
} SbGeom;

typedef struct {
  int vertices, normals, faces;
  const float *vertex, *normal;  // de a 3
  const int *face, *face_normal;  // de a 3, contando desde el comienzo de esta malla
} SbMesh;

typedef struct {
  int rows, columns;
  double size[3];     // semilados y altura máxima
  const float* data;  // rows x columns, de 0 a 1
} SbTerrain;

typedef struct {
  int group;
  double radius;
  float rgba[4];
} SbTendon;

typedef struct {
  int type, body, qpos, dof, limited;
  double range[2];
} SbJoint;

typedef struct {
  int quantity, index, first, len;  // en el orden de Quantity, en sim-core
} SbChannel;

typedef struct {
  const double* geom_pos;  // ngeom x 3
  const double* geom_mat;  // ngeom x 9, por filas
  const int *tendon_first, *tendon_points;  // ntendon
  const int* point_object;                  // -2 si ahí el recorrido se corta
  const double* point;                      // de a 3
  double com[3], velocity[3];
  double potential, kinetic;
  int contacts;
} SbView;

// Los avisos se cuentan por mundo (mjb_warning). El manejador por defecto los
// escribiría además en MUJOCO_LOG.TXT, desde varios hilos.
static void silent_warning(const char* msg) { (void)msg; }

void sb_init(void) { mju_user_warning = silent_warning; }

mjModel* sb_load_xml(const char* path, char* error, int size) {
  return mj_loadXML(path, NULL, error, size);
}

mjModel* sb_load_buffer(const void* buffer, int64_t size) {
  return mj_loadModelBuffer(buffer, size);
}

int64_t sb_model_size(const mjModel* m) { return mj_sizeModel(m); }

void sb_model_save(const mjModel* m, void* buffer, int64_t size) {
  mj_saveModel(m, NULL, buffer, size);
}

void sb_free_model(mjModel* m) { mj_deleteModel(m); }

void sb_set_timestep(mjModel* m, double dt) { m->opt.timestep = dt; }

void sb_sizes(const mjModel* m, SbSizes* out) {
  out->nq = (int)m->nq;
  out->nv = (int)m->nv;
  out->nu = (int)m->nu;
  out->nbody = (int)m->nbody;
  out->ngeom = (int)m->ngeom;
  out->njnt = (int)m->njnt;
  out->nsensor = (int)m->nsensor;
  out->nmesh = (int)m->nmesh;
  out->nhfield = (int)m->nhfield;
  out->ntendon = (int)m->ntendon;
  out->nstate = mj_stateSize(m, mjSTATE_INTEGRATION);
  out->timestep = m->opt.timestep;
}

void sb_body(const mjModel* m, int i, SbBody* out) {
  out->mass = m->body_mass[i];
  mju_copy3(out->com, m->body_ipos + 3 * i);
  out->root = m->body_rootid[i];
  // Un cuerpo soldado a otro móvil también se mueve: cuenta los del ancestro.
  out->dofs = m->body_dofnum[m->body_weldid[i]];
}

// MuJoCo da prioridad al material salvo que el objeto defina su propio color.
static void pick_color(const mjModel* m, const float* own, int material, float out[4]) {
  int is_default = own[0] == 0.5f && own[1] == 0.5f && own[2] == 0.5f && own[3] == 1.0f;
  const float* color = material >= 0 && is_default ? m->mat_rgba + 4 * material : own;
  for (int k = 0; k < 4; k++) out[k] = color[k];
}

void sb_geom(const mjModel* m, int i, SbGeom* out) {
  out->type = m->geom_type[i];
  out->body = m->geom_bodyid[i];
  out->group = m->geom_group[i];
  mju_copy3(out->size, m->geom_size + 3 * i);
  mju_copy3(out->pos, m->geom_pos + 3 * i);
  mju_copy4(out->quat, m->geom_quat + 4 * i);
  out->data = m->geom_dataid[i];
  pick_color(m, m->geom_rgba + 4 * i, m->geom_matid[i], out->rgba);
}

void sb_mesh(const mjModel* m, int i, SbMesh* out) {
  out->vertices = m->mesh_vertnum[i];
  out->normals = m->mesh_normalnum[i];
  out->faces = m->mesh_facenum[i];
  out->vertex = m->mesh_vert + 3 * (size_t)m->mesh_vertadr[i];
  out->normal = m->mesh_normal + 3 * (size_t)m->mesh_normaladr[i];
  out->face = m->mesh_face + 3 * (size_t)m->mesh_faceadr[i];
  out->face_normal = m->mesh_facenormal + 3 * (size_t)m->mesh_faceadr[i];
}

void sb_terrain(const mjModel* m, int i, SbTerrain* out) {
  out->rows = m->hfield_nrow[i];
  out->columns = m->hfield_ncol[i];
  mju_copy3(out->size, m->hfield_size + 4 * i);
  out->data = m->hfield_data + m->hfield_adr[i];
}

void sb_tendon(const mjModel* m, int i, SbTendon* out) {
  out->group = m->tendon_group[i];
  out->radius = m->tendon_width[i];
  pick_color(m, m->tendon_rgba + 4 * i, m->tendon_matid[i], out->rgba);
}

void sb_joint(const mjModel* m, int i, SbJoint* out) {
  out->type = m->jnt_type[i];
  out->body = m->jnt_bodyid[i];
  out->qpos = m->jnt_qposadr[i];
  out->dof = m->jnt_dofadr[i];
  out->limited = m->jnt_limited[i];
  out->range[0] = m->jnt_range[2 * i];
  out->range[1] = m->jnt_range[2 * i + 1];
}

// Devuelve 1 y el rango si el actuador tiene límites de control.
int sb_actuator_range(const mjModel* m, int i, double range[2]) {
  range[0] = m->actuator_ctrlrange[2 * i];
  range[1] = m->actuator_ctrlrange[2 * i + 1];
  return m->actuator_ctrllimited[i];
}

int sb_sensor_len(const mjModel* m, int i) { return m->sensor_dim[i]; }

// Tipos de objeto: 0 cuerpo, 1 articulación, 2 sensor, 3 motor. Nulo si no tiene nombre.
const char* sb_name(const mjModel* m, int kind, int i) {
  static const int type[] = {mjOBJ_BODY, mjOBJ_JOINT, mjOBJ_SENSOR, mjOBJ_ACTUATOR};
  return mj_id2name(m, type[kind], i);
}

int sb_keyframe(const mjModel* m, const char* name) { return mj_name2id(m, mjOBJ_KEY, name); }

mjBatch* sb_batch(const mjModel* m, int worlds, int threads, char* error, int size) {
  mjBatchConfig config;
  mjb_defaultConfig(&config);
  config.nthread = threads;
  return mjb_makeBatch(m, worlds, &config, error, size);
}

double* sb_state_component(mjBatch* b, int which, int* size) {
  static const int component[] = {mjSTATE_QPOS, mjSTATE_QVEL, mjSTATE_CTRL, mjSTATE_XFRC_APPLIED};
  return mjb_stateComponent(b, component[which], size);
}

// Suma de los avisos que indican que la simulación de un mundo se volvió inválida.
int sb_unstable(mjBatch* b, int world) {
  const mjWarningStat* w = mjb_warning(b) + (size_t)world * mjNWARNING;
  return w[mjWARN_BADQPOS].number + w[mjWARN_BADQVEL].number + w[mjWARN_BADQACC].number;
}

void sb_clear_warnings(mjBatch* b, int world) {
  mjWarningStat* w = mjb_warning(b) + (size_t)world * mjNWARNING;
  for (int i = 0; i < mjNWARNING; i++) w[i] = (mjWarningStat){0, 0};
}

typedef struct {
  const SbChannel* channels;
  int count, width;
  float* out;  // mundos x width
} SbRead;

// Suma de las fuerzas normales de los contactos de un cuerpo.
static mjtNum contact_force(const mjModel* m, const mjData* d, int body) {
  mjtNum total = 0;
  for (int i = 0; i < d->ncon; i++) {
    const int* geom = d->contact[i].geom;
    int touches = 0;
    for (int k = 0; k < 2; k++) touches |= geom[k] >= 0 && m->geom_bodyid[geom[k]] == body;
    if (!touches) continue;
    mjtNum force[6];
    mj_contactForce(m, d, i, force);
    total += force[0];
  }
  return total;
}

static void read_world(const mjModel* m, mjData* d, int world, void* arg) {
  const SbRead* read = arg;
  float* out = read->out + (size_t)world * read->width;
  mj_forward(m, d);
  int accelerations = 0;
  for (int c = 0; c < read->count; c++) {
    const SbChannel* ch = read->channels + c;
    int i = ch->index;
    mjtNum buffer[6];
    const mjtNum* source = buffer;
    switch (ch->quantity) {
      case 0: source = d->qpos + m->jnt_qposadr[i]; break;
      case 1: source = d->qvel + m->jnt_dofadr[i]; break;
      case 2: source = d->xipos + 3 * i; break;
      case 3: source = d->xquat + 4 * i; break;
      case 4:
      case 5:
        // MuJoCo entrega primero el giro y después la velocidad.
        mj_objectVelocity(m, d, mjOBJ_BODY, i, buffer, 0);
        if (ch->quantity == 4) source = buffer + 3;
        break;
      case 6: mj_objectVelocity(m, d, mjOBJ_XBODY, i, buffer, 1); break;
      case 7:
        if (!accelerations) mj_rnePostConstraint(m, d);
        accelerations = 1;
        mj_objectAcceleration(m, d, mjOBJ_XBODY, i, buffer, 1);
        source = buffer + 3;
        break;
      case 8: buffer[0] = contact_force(m, d, i); break;
      case 9: source = d->sensordata + m->sensor_adr[i]; break;
      case 10: source = d->actuator_length + m->actuator_outadr[i]; break;
      case 11: source = d->actuator_velocity + m->actuator_outadr[i]; break;
      case 12: source = d->actuator_force + m->actuator_outadr[i]; break;
    }
    for (int k = 0; k < ch->len; k++) *out++ = (float)source[ch->first + k];
  }
}

// Lee canales de todos los mundos sin guardar nada en ellos: calcular fuerzas modifica el
// punto de partida del próximo paso, y leer no debe cambiar el resultado.
int sb_read(mjBatch* b, const SbChannel* channels, int count, int width, float* out) {
  SbRead read = {channels, count, width, out};
  return mjb_apply(b, NULL, 0, read_world, &read, 0);
}

mjData* sb_view_new(const mjModel* m) { return mj_makeData(m); }

void sb_view_free(mjData* d) { mj_deleteData(d); }

// Calcula lo que se dibuja sobre una copia: el lote no se modifica.
void sb_view_update(mjBatch* b, int world, mjData* d, SbView* out) {
  const mjModel* m = mjb_model(b);
  mjb_getData(b, world, d);
  mj_fwdPosition(m, d);
  mj_fwdVelocity(m, d);
  mj_energyPos(m, d);
  mj_energyVel(m, d);
  mj_subtreeVel(m, d);
  int body = m->nbody > 1 ? 1 : 0;
  out->geom_pos = d->geom_xpos;
  out->geom_mat = d->geom_xmat;
  out->tendon_first = d->ten_wrapadr;
  out->tendon_points = d->ten_wrapnum;
  out->point_object = d->wrap_obj;
  out->point = d->wrap_xpos;
  mju_copy3(out->com, d->subtree_com + 3 * body);
  mju_copy3(out->velocity, d->subtree_linvel + 3 * body);
  out->potential = d->energy[0];
  out->kinetic = d->energy[1];
  out->contacts = d->ncon;
}
