// Puente mínimo con MuJoCo. Las estructuras mjModel y mjData cambian entre versiones,
// así que su disposición en memoria solo la conoce este archivo, compilado contra los
// encabezados oficiales. Rust ve estructuras propias y pequeñas.

#include <mujoco/mjbatch.h>
#include <mujoco/mujoco.h>

typedef struct {
  int nq, nv, nu, nbody, ngeom, njnt, nstate;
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
  double size[3], pos[3], quat[4];
  float rgba[4];
} SbGeom;

typedef struct {
  int type, qpos, dof;
} SbJoint;

typedef struct {
  const double* geom_pos;  // ngeom x 3
  const double* geom_mat;  // ngeom x 9, por filas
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

void sb_geom(const mjModel* m, int i, SbGeom* out) {
  out->type = m->geom_type[i];
  out->body = m->geom_bodyid[i];
  out->group = m->geom_group[i];
  mju_copy3(out->size, m->geom_size + 3 * i);
  mju_copy3(out->pos, m->geom_pos + 3 * i);
  mju_copy4(out->quat, m->geom_quat + 4 * i);
  // MuJoCo da prioridad al material salvo que la geometría defina su propio color.
  const float* color = m->geom_rgba + 4 * i;
  int is_default = color[0] == 0.5f && color[1] == 0.5f && color[2] == 0.5f && color[3] == 1.0f;
  if (m->geom_matid[i] >= 0 && is_default) color = m->mat_rgba + 4 * m->geom_matid[i];
  for (int k = 0; k < 4; k++) out->rgba[k] = color[k];
}

void sb_joint(const mjModel* m, int i, SbJoint* out) {
  out->type = m->jnt_type[i];
  out->qpos = m->jnt_qposadr[i];
  out->dof = m->jnt_dofadr[i];
}

// Devuelve 1 y el rango si el actuador tiene límites de control.
int sb_actuator_range(const mjModel* m, int i, double range[2]) {
  range[0] = m->actuator_ctrlrange[2 * i];
  range[1] = m->actuator_ctrlrange[2 * i + 1];
  return m->actuator_ctrllimited[i];
}

const char* sb_actuator_name(const mjModel* m, int i) { return mj_id2name(m, mjOBJ_ACTUATOR, i); }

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
  mju_copy3(out->com, d->subtree_com + 3 * body);
  mju_copy3(out->velocity, d->subtree_linvel + 3 * body);
  out->potential = d->energy[0];
  out->kinetic = d->energy[1];
  out->contacts = d->ncon;
}
